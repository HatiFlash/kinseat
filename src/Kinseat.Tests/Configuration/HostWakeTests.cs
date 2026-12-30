using System.Net;
using MultiSeat.Service.Configuration;
using Xunit;

namespace MultiSeat.Tests.Configuration;

public class HostWakeTests
{
    [Theory]
    [InlineData("192.168.1.20", 24, "192.168.1.255")]
    [InlineData("10.4.5.6", 22, "10.4.7.255")]
    [InlineData("172.16.200.3", 16, "172.16.255.255")]
    [InlineData("192.168.1.20", 32, null)]
    [InlineData("192.168.1.20", 0, null)]
    [InlineData("fd00::1", 24, null)]
    public void TheBroadcastAddressFollowsTheRealNetworkSize(string address, int prefix, string? expected) =>
        Assert.Equal(expected, HostWake.Broadcast(IPAddress.Parse(address), prefix)?.ToString());

    [Fact]
    public void OnlyTheAddressOfOneNetworkCardIsGiven()
    {
        Assert.Equal("02:0a:ff:00:01:9c", HostWake.FormatMac([0x02, 0x0A, 0xFF, 0x00, 0x01, 0x9C]));
        Assert.Null(HostWake.FormatMac([]));
        Assert.Null(HostWake.FormatMac(new byte[6]));
        Assert.Null(HostWake.FormatMac([0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF]));
        Assert.Null(HostWake.FormatMac(new byte[8]));
    }

    [Fact]
    public void LoopbackCannotBeSwitchedOn()
    {
        Assert.Null(HostWake.TargetFor(null));
        Assert.Null(HostWake.TargetFor(IPAddress.Loopback));
        Assert.Null(HostWake.TargetFor(IPAddress.IPv6Loopback));
    }

    [Fact]
    public void TheCardIsReadyOnlyWhenEveryDriverSettingAllowsIt()
    {
        Assert.True(HostWake.KeywordsReady(new Dictionary<string, string>()));
        Assert.True(HostWake.KeywordsReady(new Dictionary<string, string> { ["*WakeOnMagicPacket"] = "1" }));
        Assert.False(HostWake.KeywordsReady(new Dictionary<string, string>
            { ["*WakeOnMagicPacket"] = "1", ["S5WakeOnLan"] = "0" }));
    }

    [Fact]
    public void TheCardIsFoundInTheListOfPowercfg()
    {
        const string list = "Souris HID (004)\r\nExample 2.5GbE Family Controller #2\r\n\r\n";
        Assert.True(HostWake.Listed(list, "Example 2.5GbE Family Controller #2"));
        Assert.False(HostWake.Listed(list, "Example 2.5GbE Family Controller"));
        Assert.Null(HostWake.Listed(list, "Contrôleur réseau"));
        Assert.Null(HostWake.Listed(null, "Example"));
    }

    [Fact]
    public async Task ReadingTheSettingsNeverFails()
    {
        var status = await HostWake.ReadAsync(CancellationToken.None);
        Assert.False(status.RestartNeeded);
        Assert.True(status.Supported || !status.AdapterReady);
    }
}
