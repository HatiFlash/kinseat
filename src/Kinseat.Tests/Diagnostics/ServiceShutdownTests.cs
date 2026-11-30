using System.ComponentModel;
using MultiSeat.Service;
using Xunit;

namespace MultiSeat.Tests.Diagnostics;

public class ServiceShutdownTests
{
    private static void EventLogWrite() => throw new Win32Exception(1717);

    [Fact]
    public void CancellationDuringShutdown_OnlyIgnoresEventLogRpcFailure()
    {
        using var stop = new CancellationTokenSource();
        stop.Token.Register(EventLogWrite);
        stop.Token.Register(() => { });

        var error = Assert.Throws<AggregateException>(() => stop.Cancel());
        Assert.True(PowerAwareServiceLifetime.IsShutdownEventLogFailure(error));
        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException(error, new InvalidOperationException("real shutdown failure"))));
        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException(new Win32Exception(1717))));
    }
}
