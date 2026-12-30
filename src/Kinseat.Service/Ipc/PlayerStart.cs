using System.Security.Cryptography;
using System.Security.Cryptography.X509Certificates;
using System.Text;
using MultiSeat.Service.Sessions;
using MultiSeat.Shared.Models;

namespace MultiSeat.Service.Ipc;

/// <summary>
/// Lets a paired device start its own stopped seat. The device proves who it is by signing a
/// one-time challenge with the key it already uses for streaming, so nothing new is stored on
/// either side and removing the device from the seat also removes this right.
/// </summary>
public sealed class PlayerStart(TimeProvider clock)
{
    internal static readonly TimeSpan ChallengeLife = TimeSpan.FromSeconds(30);
    internal static readonly TimeSpan StartWindow = TimeSpan.FromMinutes(10);
    internal const int MaxChallenges = 64;
    internal const int MaxPerAddress = 4;
    internal const int MaxStarts = 3;

    private readonly object _sync = new();
    private readonly Dictionary<string, (Guid Server, string Address, DateTimeOffset At)> _challenges = [];
    private readonly Dictionary<Guid, List<DateTimeOffset>> _starts = [];

    /// <summary>A challenge for this server id, or null when too many are waiting.</summary>
    internal string? Issue(Guid server, string address)
    {
        lock (_sync)
        {
            var now = clock.GetUtcNow();
            foreach (var old in _challenges.Where(c => now - c.Value.At > ChallengeLife).Select(c => c.Key).ToArray())
                _challenges.Remove(old);
            if (_challenges.Count >= MaxChallenges || _challenges.Values.Count(c => c.Address == address) >= MaxPerAddress)
                return null;
            var nonce = Convert.ToHexStringLower(RandomNumberGenerator.GetBytes(32));
            _challenges[nonce] = (server, address, now);
            return nonce;
        }
    }

    /// <summary>True once per challenge, for the server and address it was issued to.</summary>
    internal bool Consume(string nonce, Guid server, string address)
    {
        lock (_sync)
            return _challenges.Remove(nonce, out var c) && c.Server == server && c.Address == address
                && clock.GetUtcNow() - c.At <= ChallengeLife;
    }

    /// <summary>A seat that keeps failing is not started over and over by its player.</summary>
    internal bool TryUseStart(Guid seatId)
    {
        lock (_sync)
        {
            if (!_starts.TryGetValue(seatId, out var recent)) _starts[seatId] = recent = [];
            var now = clock.GetUtcNow();
            recent.RemoveAll(t => now - t >= StartWindow);
            if (recent.Count >= MaxStarts) return false;
            recent.Add(now);
            return true;
        }
    }

    internal static byte[] Message(Guid server, string nonce) =>
        Encoding.UTF8.GetBytes($"Kinseat seat start v1\n{server:D}\n{nonce}\n");

    internal static bool IsPaired(IEnumerable<string> certificates, Guid server, string nonce, byte[] signature)
    {
        var message = Message(server, nonce);
        foreach (var pem in certificates)
        {
            try
            {
                using var certificate = X509Certificate2.CreateFromPem(pem);
                using var key = certificate.GetRSAPublicKey();
                if (key?.VerifyData(message, signature, HashAlgorithmName.SHA256, RSASignaturePadding.Pkcs1) == true)
                    return true;
            }
            catch (CryptographicException) { /* an unreadable entry proves nothing */ }
        }
        return false;
    }

    /// <summary>Why this seat cannot be started by its player, or null when it can.</summary>
    internal static string? Refusal(SeatInfo seat) =>
        seat.ClosedByHost ? "closed_by_host"
        : seat.Status is SeatStatus.Ready or SeatStatus.Streaming ? "stream_stopped"
        : !SeatManager.IsDormant(seat.Status) ? "starting"
        : !seat.PlayerCanStart ? "not_allowed"
        : null;
}
