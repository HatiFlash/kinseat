using Microsoft.Extensions.Logging.Abstractions;
using Microsoft.Extensions.Options;
using MultiSeat.Service;
using MultiSeat.Service.Configuration;
using MultiSeat.Service.Emulators;
using MultiSeat.Service.Sessions;
using MultiSeat.Service.Streaming;
using MultiSeat.Shared.Models;
using Xunit;

namespace MultiSeat.Tests.Sessions;

/// <summary>
/// A seat that is Idle or in Error comes back as itself: same id, same port, so the devices
/// paired to it keep working.
/// </summary>
public class SeatRelaunchTests
{
    private static SeatManager Manager(PortAllocator? ports = null, int maxSeats = 4) => new(
        NullLogger<SeatManager>.Instance, Options.Create(new MultiSeatOptions { MaxSeats = maxSeats }),
        accounts: null!, sessionLauncher: null!, processInjector: null!, displayManager: null!,
        apolloManager: null!, configBuilder: null!, portAllocator: ports ?? new PortAllocator(), firewall: null!,
        audioRouter: null!, controllerManager: null!, inputRouter: null!, inputHookManager: null!,
        hidHide: null!, onConnectApps: null!, serverQuery: null!, hostApollo: null!,
        emulatorSeeders: Array.Empty<IEmulatorConfigSeeder>(), lifecycleGate: new SeatLifecycleGate());

    private static SeatInfo Seat(SeatStatus status, string account = "Alice", int port = 0) =>
        new() { AccountName = account, Status = status, PortBase = port };

    [Theory]
    [InlineData(SeatStatus.Ready)]
    [InlineData(SeatStatus.Streaming)]
    [InlineData(SeatStatus.Provisioning)]
    [InlineData(SeatStatus.TearingDown)]
    public async Task RunningSeatIsNeverRelaunched(SeatStatus status)
    {
        var manager = Manager();
        var seat = Seat(status);
        manager.RegisterSeatDirect(seat);
        await Assert.ThrowsAnyAsync<InvalidOperationException>(() => manager.RelaunchSeatAsync(seat.Id, default));
        Assert.Equal(status, seat.Status);
    }

    [Fact]
    public async Task UnknownSeatIsNotFound() =>
        await Assert.ThrowsAsync<SeatNotFoundException>(() => Manager().RelaunchSeatAsync(Guid.NewGuid(), default));

    [Fact]
    public async Task FailedRelaunchLeavesTheSeatInErrorWithItsPortAndRelaunchable()
    {
        var ports = new PortAllocator();
        var port = ports.Allocate();
        ports.Release(port); // what a failed provisioning does
        var manager = Manager(ports);
        var seat = Seat(SeatStatus.Error, port: port);
        manager.RegisterSeatDirect(seat);
        manager.MarkProvisionFailedDirect(seat.Id);

        // The null account manager stands for a failure before the pipeline starts.
        for (var attempt = 0; attempt < 2; attempt++)
        {
            await Assert.ThrowsAnyAsync<Exception>(() => manager.RelaunchSeatAsync(seat.Id, default));
            Assert.Equal(SeatStatus.Error, seat.Status);
            Assert.NotNull(seat.ErrorMessage);
            Assert.Equal(port, seat.PortBase);
            Assert.NotEqual(port, new Func<int>(() => { var p = ports.Allocate(); ports.Release(p); return p; })());
        }
        Assert.Same(seat, manager.GetSeat(seat.Id));
    }

    [Fact]
    public async Task AccountAlreadyRunningOrFullHostRefusesWithoutTouchingTheSeat()
    {
        var manager = Manager();
        var idle = Seat(SeatStatus.Idle);
        manager.RegisterSeatDirect(idle);
        manager.RegisterSeatDirect(Seat(SeatStatus.Ready, "ALICE"));
        await Assert.ThrowsAsync<ResourceConflictException>(() => manager.RelaunchSeatAsync(idle.Id, default));
        Assert.Equal(SeatStatus.Idle, idle.Status);

        var full = Manager(maxSeats: 1);
        full.RegisterSeatDirect(idle);
        full.RegisterSeatDirect(Seat(SeatStatus.Ready, "Bob"));
        await Assert.ThrowsAsync<CapacityExhaustedException>(() => full.RelaunchSeatAsync(idle.Id, default));
        Assert.Equal(SeatStatus.Idle, idle.Status);
    }

    [Fact]
    public async Task CreatingASeatForADormantAccountReusesItInsteadOfAddingASecondOne()
    {
        var manager = Manager();
        var seat = Seat(SeatStatus.Error, port: 47984);
        manager.RegisterSeatDirect(seat);
        await Assert.ThrowsAnyAsync<Exception>(() => manager.ProvisionSeatAsync(
            new SeatRequest { AccountName = "alice", Width = 1280, Height = 720, Fps = 30 }, default));
        Assert.Same(seat, Assert.Single(manager.GetAllSeats()));
        Assert.Equal((1280, 720, 30), (seat.Width, seat.Height, seat.Fps));
    }

    [Fact]
    public async Task ASlowReadingNeverHoldsItsCaller()
    {
        var gate = new TaskCompletionSource();
        var calls = 0;
        var value = new MultiSeat.Service.Monitoring.BackgroundValue<string>(
            () => { Interlocked.Increment(ref calls); gate.Task.Wait(); return "carte"; },
            TimeSpan.FromMinutes(1));

        Assert.Null(value.Get());
        Assert.Null(value.Get());
        gate.SetResult();
        for (var i = 0; i < 200 && value.Get() is null; i++) await Task.Delay(10);

        Assert.Equal("carte", value.Get());
        Assert.Equal(1, calls);
    }

    [Fact]
    public void GateFilesAreRemovedExceptThoseOfAnotherStartingSeat()
    {
        var dir = Directory.CreateTempSubdirectory("kinseat-gate-").FullName;
        try
        {
            string Make(string name, TimeSpan age)
            {
                var path = Path.Combine(dir, name);
                File.WriteAllText(path, "x");
                File.SetLastWriteTimeUtc(path, DateTime.UtcNow - age);
                return path;
            }
            var own = Make("ms_inputdesktop_gate_own.txt", TimeSpan.Zero);
            var old = Make("ms_inputdesktop_gate_old.txt", TimeSpan.FromDays(3));
            var other = Make("ms_inputdesktop_gate_other.txt", TimeSpan.FromSeconds(5));
            var unrelated = Make("seats.json", TimeSpan.FromDays(3));

            SeatManager.DeleteGateFiles(dir, own, DateTime.UtcNow);

            Assert.False(File.Exists(own));
            Assert.False(File.Exists(old));
            Assert.True(File.Exists(other));
            Assert.True(File.Exists(unrelated));
        }
        finally { Directory.Delete(dir, true); }
    }

    [Fact]
    public async Task ClosingKeepsTheSeatAndItsPort()
    {
        var ports = new PortAllocator();
        var manager = Manager(ports);
        var seat = Seat(SeatStatus.Streaming, port: ports.Allocate());
        seat.SessionId = 4;
        manager.RegisterSeatDirect(seat);

        await manager.CloseSeatAsync(seat.Id, default);

        Assert.Same(seat, manager.GetSeat(seat.Id));
        Assert.Equal((SeatStatus.Idle, -1), (seat.Status, seat.SessionId));
        Assert.False(ports.TryReserve(seat.PortBase));
        Assert.Equal(0, manager.ActiveSeatCount);
    }

    [Fact]
    public void RequestKeepsWhatItDoesNotMention()
    {
        var seat = Seat(SeatStatus.Error);
        seat.DisplayName = "Salon"; seat.LaunchApp = "game.exe"; seat.AutoStart = true;
        SeatManager.ApplyRequest(seat, new SeatRequest { AccountName = "Alice", VramBudgetMb = 2048 });
        Assert.Equal(("Salon", "game.exe", true, 2048),
            (seat.DisplayName, seat.LaunchApp, seat.AutoStart, seat.VramBudgetMb));
    }
}
