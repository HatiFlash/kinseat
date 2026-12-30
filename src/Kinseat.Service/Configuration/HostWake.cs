using System.Diagnostics;
using System.Net;
using System.Net.NetworkInformation;
using System.Net.Sockets;
using Microsoft.Win32;
using MultiSeat.Service.Ipc;

namespace MultiSeat.Service.Configuration;

/// <summary>What a Client needs to switch this PC on later: network card address and local broadcast address.</summary>
public sealed record WakeTarget(string Mac, string? Broadcast);

/// <summary>
/// Wake-on-LAN: the address given to the Clients, and the Windows settings that allow it.
///
/// The settings are the driver's own registry keywords, not the NetAdapter power management
/// classes: those answer "a device attached to the system is not functioning" on a common Realtek
/// card (seen 2026-12-30), while the keywords are readable there. A driver reads them when it
/// loads, so a change applies at the next restart and never cuts the network of a running seat.
///
/// Windows does not arm the card at all after a Fast Startup shutdown, and leaves a full shutdown
/// to the firmware: https://learn.microsoft.com/troubleshoot/windows-client/setup-upgrade-and-drivers/wake-on-lan-feature
/// </summary>
public static class HostWake
{
    private const string NetClass = @"SYSTEM\CurrentControlSet\Control\Class\{4d36e972-e325-11ce-bfc1-08002be10318}";
    private const string SessionPower = @"SYSTEM\CurrentControlSet\Control\Session Manager\Power";
    private const string Power = @"SYSTEM\CurrentControlSet\Control\Power";

    /// <summary>"1" allows the wake on all of them; a driver only has some.</summary>
    internal static readonly string[] Keywords =
        ["*WakeOnMagicPacket", "S5WakeOnLan", "WakeOnMagicPacketFromS5", "EnablePME"];

    /// <param name="Supported">The driver has a wake setting, or Windows lists the card as able to wake the PC.</param>
    public sealed record Status(string? Adapter, bool Wireless, bool Supported, bool AdapterReady,
        bool FastStartup, bool RestartNeeded);

    // ------------------------------------------------------------ Address given to the Clients

    /// <summary>The card that holds this local address. Null for loopback, VPN and the like.</summary>
    public static WakeTarget? TargetFor(IPAddress? local)
    {
        if (local is null) return null;
        if (local.IsIPv4MappedToIPv6) local = local.MapToIPv4();
        foreach (var card in NetworkInterface.GetAllNetworkInterfaces())
        {
            if (!IsLan(card)) continue;
            var addresses = card.GetIPProperties().UnicastAddresses;
            if (!addresses.Any(a => SameAddress(a.Address, local))) continue;
            if (FormatMac(card.GetPhysicalAddress().GetAddressBytes()) is not { } mac) return null;
            var v4 = addresses.FirstOrDefault(a => a.Address.Equals(local) && Is4(a))
                ?? addresses.FirstOrDefault(Is4);
            return new WakeTarget(mac, v4 is null ? null : Broadcast(v4.Address, v4.PrefixLength)?.ToString());
        }
        return null;
    }

    private static bool Is4(UnicastIPAddressInformation a) => a.Address.AddressFamily == AddressFamily.InterNetwork;

    private static bool SameAddress(IPAddress a, IPAddress b) => a.GetAddressBytes().AsSpan().SequenceEqual(b.GetAddressBytes());

    private static bool IsLan(NetworkInterface card) =>
        card.OperationalStatus == OperationalStatus.Up &&
        card.NetworkInterfaceType is NetworkInterfaceType.Ethernet or NetworkInterfaceType.GigabitEthernet
            or NetworkInterfaceType.Wireless80211;

    /// <summary>aa:bb:cc:dd:ee:ff, or null when it is not the address of a single network card.</summary>
    internal static string? FormatMac(byte[] mac) =>
        mac.Length == 6 && (mac[0] & 1) == 0 && mac.Any(b => b != 0)
            ? string.Join(':', mac.Select(b => b.ToString("x2"))) : null;

    internal static IPAddress? Broadcast(IPAddress address, int prefix)
    {
        if (address.AddressFamily != AddressFamily.InterNetwork || prefix is < 1 or > 30) return null;
        var bytes = address.GetAddressBytes();
        for (var bit = prefix; bit < 32; bit++) bytes[bit / 8] |= (byte)(0x80 >> (bit % 8));
        return new IPAddress(bytes);
    }

    // ------------------------------------------------------------ Windows settings

    public static async Task<Status> ReadAsync(CancellationToken ct)
    {
        var card = MainCard();
        if (card is null) return new Status(null, false, false, false, FastStartup(), false);
        var values = ReadKeywords(card.Id);
        var supported = await SupportedAsync(card, values, ct);
        var ready = supported && KeywordsReady(values)
            && Listed(await PowerCfgAsync(ct, "/devicequery", "wake_armed"), card.Description) != false;
        return new Status(card.Description, card.NetworkInterfaceType == NetworkInterfaceType.Wireless80211,
            supported, ready, FastStartup(), false);
    }

    /// <summary>Allows the wake on the main card and turns Fast Startup off.</summary>
    public static async Task<Status> PrepareAsync(ILogger logger, CancellationToken ct)
    {
        var restart = false;
        if (MainCard() is { } card && ReadKeywords(card.Id) is var values && await SupportedAsync(card, values, ct))
        {
            var off = values.Where(v => v.Value != "1").ToArray();
            if (off.Length > 0)
            {
                using var key = OpenDriver(card.Id, writable: true)
                    ?? throw new AdminFault("unavailable", "Réglages de la carte réseau introuvables");
                foreach (var (name, value) in off)
                {
                    key.SetValue(name, "1", RegistryValueKind.String);
                    logger.LogInformation("Wake-on-LAN: {Card}: {Keyword} {Old} -> 1", card.Description, name, value);
                }
                restart = true;
            }
            if (Listed(await PowerCfgAsync(ct, "/devicequery", "wake_armed"), card.Description) == false)
                await PowerCfgAsync(ct, "/deviceenablewake", card.Description);
        }
        if (FastStartup())
        {
            using var key = Registry.LocalMachine.OpenSubKey(SessionPower, writable: true);
            key?.SetValue("HiberbootEnabled", 0, RegistryValueKind.DWord);
            logger.LogInformation("Wake-on-LAN: Fast Startup turned off");
        }
        return await ReadAsync(ct) with { RestartNeeded = restart };
    }

    private static async Task<bool> SupportedAsync(NetworkInterface card, Dictionary<string, string> values, CancellationToken ct) =>
        values.Count > 0 || Listed(await PowerCfgAsync(ct, "/devicequery", "wake_programmable"), card.Description) == true;

    internal static bool KeywordsReady(IReadOnlyDictionary<string, string> values) => values.Values.All(v => v == "1");

    /// <summary>Whether powercfg lists this card. Null when its name cannot be compared (console encoding).</summary>
    internal static bool? Listed(string? devices, string card) =>
        devices is null || !card.All(char.IsAscii) ? null
            : devices.Split('\n').Any(line => line.Trim().Equals(card, StringComparison.OrdinalIgnoreCase));

    /// <summary>
    /// The card used to reach the network. A Hyper-V switch puts its own card in front of the real
    /// one, with the same address: the settings are on the real one.
    /// </summary>
    private static NetworkInterface? MainCard()
    {
        var cards = NetworkInterface.GetAllNetworkInterfaces();
        var main = cards.Where(IsLan).FirstOrDefault(c =>
            c.GetIPProperties().GatewayAddresses.Any(g => !g.Address.Equals(IPAddress.Any) && !g.Address.Equals(IPAddress.IPv6Any)));
        if (main is null) return null;
        var mac = main.GetPhysicalAddress();
        return cards.Where(c => c.GetPhysicalAddress().Equals(mac)).OrderByDescending(c => c.Id == main.Id)
            .FirstOrDefault(c => ReadKeywords(c.Id).Count > 0) ?? main;
    }

    private static Dictionary<string, string> ReadKeywords(string cardId)
    {
        var values = new Dictionary<string, string>();
        using var key = OpenDriver(cardId, writable: false);
        if (key is null) return values;
        foreach (var name in Keywords)
        {
            using var definition = key.OpenSubKey(@"Ndi\Params\" + name);
            if ((key.GetValue(name) ?? definition?.GetValue("default"))?.ToString() is { } value) values[name] = value;
        }
        return values;
    }

    private static RegistryKey? OpenDriver(string cardId, bool writable)
    {
        using var all = Registry.LocalMachine.OpenSubKey(NetClass);
        foreach (var name in all?.GetSubKeyNames() ?? [])
        {
            // The class also holds « Properties », which nobody may read.
            if (name.Length != 4 || !name.All(char.IsAsciiDigit)) continue;
            using var driver = all!.OpenSubKey(name);
            if (string.Equals(driver?.GetValue("NetCfgInstanceId") as string, cardId, StringComparison.OrdinalIgnoreCase))
                return Registry.LocalMachine.OpenSubKey($@"{NetClass}\{name}", writable);
        }
        return null;
    }

    /// <summary>Fast Startup hibernates the system on shutdown, so it needs hibernation.</summary>
    private static bool FastStartup()
    {
        using var session = Registry.LocalMachine.OpenSubKey(SessionPower);
        using var power = Registry.LocalMachine.OpenSubKey(Power);
        var hibernation = power?.GetValue("HibernateEnabled") ?? power?.GetValue("HibernateEnabledDefault");
        return session?.GetValue("HiberbootEnabled") is 1 && hibernation is not 0;
    }

    private static async Task<string?> PowerCfgAsync(CancellationToken ct, params string[] arguments)
    {
        try
        {
            using var process = new Process { StartInfo = new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "powercfg.exe"))
            { UseShellExecute = false, CreateNoWindow = true, RedirectStandardOutput = true } };
            foreach (var argument in arguments) process.StartInfo.ArgumentList.Add(argument);
            process.Start();
            var output = await process.StandardOutput.ReadToEndAsync(ct);
            await process.WaitForExitAsync(ct);
            return process.ExitCode == 0 ? output : null;
        }
        catch (System.ComponentModel.Win32Exception) { return null; }
    }
}
