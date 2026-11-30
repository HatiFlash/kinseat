using System.ComponentModel;
using MultiSeat.Service;
using MultiSeat.Service.Logging;
using Microsoft.Extensions.Logging;
using Xunit;

namespace MultiSeat.Tests.Diagnostics;

public class ServiceShutdownTests
{
    [Theory]
    [InlineData(1717)]
    [InlineData(1722)]
    public void EventLogProvider_IgnoresRpcFailureOnlyAfterShutdown(int error)
    {
        using var provider = new ShutdownSafeEventLogProvider(new ThrowingProvider(() => new Win32Exception(error)));
        var logger = provider.CreateLogger("test");
        Assert.Throws<Win32Exception>(() => logger.LogWarning("before shutdown"));
        provider.BeginShutdown();
        logger.LogWarning("during shutdown");
    }

    [Fact]
    public void EventLogProvider_PropagatesUnrelatedFailureDuringShutdown()
    {
        using var provider = new ShutdownSafeEventLogProvider(new ThrowingProvider(() => new Win32Exception(5)));
        provider.BeginShutdown();
        Assert.Throws<Win32Exception>(() => provider.CreateLogger("test").LogWarning("still fails"));
    }

    private sealed class ThrowingProvider(Func<Exception> error) : ILoggerProvider
    {
        public ILogger CreateLogger(string categoryName) => new ThrowingLogger(error);
        public void Dispose() { }
    }

    private sealed class ThrowingLogger(Func<Exception> error) : ILogger
    {
        public IDisposable? BeginScope<TState>(TState state) where TState : notnull => null;
        public bool IsEnabled(LogLevel logLevel) => true;
        public void Log<TState>(LogLevel logLevel, EventId eventId, TState state,
            Exception? exception, Func<TState, Exception?, string> formatter) => throw error();
    }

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
