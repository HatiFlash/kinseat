using System.ComponentModel;
using MultiSeat.Service;
using Xunit;

namespace MultiSeat.Tests.Diagnostics;

public class ServiceShutdownTests
{
    [Fact]
    public void ShutdownFilter_SwallowsWin32_1717_Alone()
    {
        using var stop = new CancellationTokenSource();
        stop.Token.Register(() => throw new Win32Exception(1717));
        stop.Token.Register(() => { });

        var error = Assert.Throws<AggregateException>(() => stop.Cancel());
        Assert.True(PowerAwareServiceLifetime.IsShutdownEventLogFailure(error));
        Assert.True(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException(new Win32Exception(1717))));
    }

    [Fact]
    public void ShutdownFilter_SwallowsEventLogInvalidOperationException()
    {
        var fromSource = new InvalidOperationException("EventLog unavailable")
        {
            Source = "System.Diagnostics.EventLog"
        };
        var wrapping1717 = new InvalidOperationException("WriteEntry failed", new Win32Exception(1717));

        Assert.True(PowerAwareServiceLifetime.IsShutdownEventLogFailure(new AggregateException(fromSource)));
        Assert.True(PowerAwareServiceLifetime.IsShutdownEventLogFailure(new AggregateException(wrapping1717)));
    }

    [Fact]
    public void ShutdownFilter_PropagatesOtherExceptions()
    {
        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException(new InvalidOperationException("real shutdown failure"))));
        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException(new Win32Exception(5))));
        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(
            new AggregateException()));
    }

    [Fact]
    public void ShutdownFilter_PropagatesMixedAggregateException()
    {
        var mixed = new AggregateException(
            new Win32Exception(1717),
            new InvalidOperationException("real shutdown failure"));

        Assert.False(PowerAwareServiceLifetime.IsShutdownEventLogFailure(mixed));
    }
}
