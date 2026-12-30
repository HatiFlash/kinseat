using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text.Json;
using MultiSeat.Service.Ipc;
using MultiSeat.Service.Streaming;
using MultiSeat.Shared.Models;
using Xunit;

namespace MultiSeat.Tests.Ipc;

public class PlayerStartTests
{
    private sealed class ManualClock : TimeProvider
    {
        private DateTimeOffset _utc = new(2026, 12, 30, 12, 0, 0, TimeSpan.Zero);
        public override DateTimeOffset GetUtcNow() => _utc;
        public void Advance(TimeSpan duration) => _utc += duration;
    }

    private static readonly Guid Server = Guid.Parse("1DF69D1E-B8A9-4C11-9A55-0123456789AB");

    private static (RSA Key, string Pem) Device()
    {
        var key = RSA.Create(2048);
        var request = new CertificateRequest("CN=NVIDIA GameStream Client", key,
            HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);
        using var certificate = request.CreateSelfSigned(DateTimeOffset.UtcNow.AddDays(-1), DateTimeOffset.UtcNow.AddYears(1));
        return (key, certificate.ExportCertificatePem());
    }

    private static byte[] Sign(RSA key, Guid server, string nonce) =>
        key.SignData(PlayerStart.Message(server, nonce), HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1);

    [Fact]
    public void TheVersionToldToPlayersIsTheInstallersOne()
    {
        var folder = new DirectoryInfo(AppContext.BaseDirectory);
        while (folder is not null && !File.Exists(Path.Combine(folder.FullName, "installer", "manifest.json")))
            folder = folder.Parent;
        Assert.NotNull(folder);
        using var manifest = JsonDocument.Parse(File.ReadAllText(Path.Combine(folder!.FullName, "installer", "manifest.json")));
        Assert.Equal(manifest.RootElement.GetProperty("version").GetString(),
            MultiSeat.Service.Updates.InstalledVersions.KinseatVersion);
    }

    [Fact]
    public void OnlyAPairedDeviceIsRecognisedAndOnlyForItsChallenge()
    {
        var (paired, pem) = Device();
        var (stranger, _) = Device();
        var json = JsonSerializer.Serialize(new
        {
            root = new { uniqueid = Server.ToString("D").ToUpperInvariant(),
                named_devices = new object[] { new { name = "abîmé", cert = "pas un certificat" }, new { name = "PC", cert = pem } } }
        });
        var pairing = ApolloConfigBuilder.ParsePairing(json);
        Assert.NotNull(pairing);
        Assert.Equal(Server, pairing!.Value.ServerId);
        var certificates = pairing.Value.Certificates;
        var signature = Sign(paired, Server, "n1");
        Assert.True(PlayerStart.IsPaired(certificates, Server, "n1", signature));
        Assert.False(PlayerStart.IsPaired(certificates, Server, "n2", signature));
        Assert.False(PlayerStart.IsPaired(certificates, Guid.NewGuid(), "n1", signature));
        Assert.False(PlayerStart.IsPaired(certificates, Server, "n1", Sign(stranger, Server, "n1")));
        Assert.False(PlayerStart.IsPaired([], Server, "n1", signature));
    }

    [Theory]
    [InlineData("")]
    [InlineData("{}")]
    [InlineData("{\"root\":{\"uniqueid\":\"x\"}}")]
    [InlineData("{\"root\":[]}")]
    public void UnreadablePairingStateMatchesNothing(string json) =>
        Assert.Null(ApolloConfigBuilder.ParsePairing(json));

    [Fact]
    public void ChallengeServesOnceForItsServerAndAddressAndExpires()
    {
        var clock = new ManualClock();
        var start = new PlayerStart(clock);
        var nonce = start.Issue(Server, "a")!;
        Assert.True(start.Consume(nonce, Server, "a"));
        Assert.False(start.Consume(nonce, Server, "a"));
        Assert.False(start.Consume(start.Issue(Server, "a")!, Guid.NewGuid(), "a"));
        Assert.False(start.Consume(start.Issue(Server, "a")!, Server, "b"));
        var late = start.Issue(Server, "a")!;
        clock.Advance(PlayerStart.ChallengeLife + TimeSpan.FromSeconds(1));
        Assert.False(start.Consume(late, Server, "a"));
        for (var i = 0; i < PlayerStart.MaxPerAddress; i++) Assert.NotNull(start.Issue(Server, "c"));
        Assert.Null(start.Issue(Server, "c"));
        Assert.NotNull(start.Issue(Server, "d"));
    }

    [Fact]
    public void ASeatIsNotStartedOverAndOver()
    {
        var clock = new ManualClock();
        var start = new PlayerStart(clock);
        var seat = Guid.NewGuid();
        for (var i = 0; i < PlayerStart.MaxStarts; i++) Assert.True(start.TryUseStart(seat));
        Assert.False(start.TryUseStart(seat));
        Assert.True(start.TryUseStart(Guid.NewGuid()));
        clock.Advance(PlayerStart.StartWindow);
        Assert.True(start.TryUseStart(seat));
    }

    [Theory]
    [InlineData(SeatStatus.Idle, false, true, null)]
    [InlineData(SeatStatus.Error, false, true, null)]
    [InlineData(SeatStatus.Idle, true, true, "closed_by_host")]
    [InlineData(SeatStatus.TearingDown, true, true, "closed_by_host")]
    [InlineData(SeatStatus.Idle, false, false, "not_allowed")]
    [InlineData(SeatStatus.Provisioning, false, true, "starting")]
    [InlineData(SeatStatus.Ready, false, true, "stream_stopped")]
    public void RefusalFollowsTheHostsChoice(SeatStatus status, bool closed, bool allowed, string? expected) =>
        Assert.Equal(expected, PlayerStart.Refusal(new SeatInfo
        { AccountName = "Alice", Status = status, ClosedByHost = closed, PlayerCanStart = allowed }));
}
