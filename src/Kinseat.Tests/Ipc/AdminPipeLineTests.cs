using System.Text;
using System.Text.Json;
using MultiSeat.Service.Ipc;
using Xunit;

namespace MultiSeat.Tests.Ipc;

public class AdminPipeLineTests
{
    /// <summary>Hands out at most <paramref name="chunk"/> bytes per read, as a pipe may.</summary>
    private sealed class Chunked(byte[] data, int chunk) : MemoryStream(data)
    {
        public override ValueTask<int> ReadAsync(Memory<byte> buffer, CancellationToken ct = default) =>
            base.ReadAsync(buffer[..Math.Min(chunk, buffer.Length)], ct);
    }

    private static Task<byte[]?> Read(string text, int chunk) =>
        AdminPipeServer.ReadLineBoundedAsync(new Chunked(Encoding.UTF8.GetBytes(text), chunk), default);

    [Theory]
    [InlineData(1)]
    [InlineData(7)]
    [InlineData(100_000)]
    public async Task ReadsOneLineHoweverItIsCut(int chunk)
    {
        var line = "{\"message\":\"" + new string('é', 6000) + "\"}";
        Assert.Equal(line, Encoding.UTF8.GetString((await Read(line + "\nignored", chunk))!));
    }

    [Fact]
    public async Task RefusesALineWithoutEndOrTooLong()
    {
        Assert.Null(await Read("{}", 100));
        Assert.Null(await Read(new string('x', 70_000) + "\n", 100_000));
    }

    [Fact]
    public async Task FailureBehindAGenericReplyReachesTheLog()
    {
        var line = Encoding.UTF8.GetBytes("""{"id":4,"method":"seats.list","params":{}}""");
        (string Method, Exception Error)? logged = null;
        var reply = JsonSerializer.SerializeToElement(await AdminDispatcher.DispatchAsync(line,
            (_, _) => throw new InvalidOperationException("the real cause"),
            onFailure: (method, ex) => logged = (method, ex)));

        Assert.Equal("unavailable", reply.GetProperty("error").GetProperty("code").GetString());
        Assert.DoesNotContain("the real cause", reply.GetRawText());
        Assert.Equal("seats.list", logged?.Method);
        Assert.Equal("the real cause", logged?.Error.Message);
    }

    [Theory]
    [InlineData("start", null)]
    [InlineData("explode", "invalid_params")]
    public async Task StartIsAKnownSeatAction(string action, string? error)
    {
        var line = Encoding.UTF8.GetBytes(
            $$$"""{"id":5,"method":"seat.action","params":{"seatId":"{{{Guid.NewGuid()}}}","action":"{{{action}}}"}}""");
        var reply = JsonSerializer.SerializeToElement(
            await AdminDispatcher.DispatchAsync(line, (_, _) => Task.FromResult<object?>(new { ok = true })));
        Assert.Equal(error, reply.TryGetProperty("error", out var e) ? e.GetProperty("code").GetString() : null);
    }
}
