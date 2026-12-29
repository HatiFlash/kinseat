using Microsoft.Extensions.Hosting;

namespace MultiSeat.Service.Sessions;

/// <summary>Resumes saved seats once the worker's startup orphan cleanup has run.</summary>
internal sealed class SeatRestoreService(SeatManager seats,
    Monitoring.SeatReconcileRequests reconcile, ILogger<SeatRestoreService> logger)
    : BackgroundService
{
    protected override async Task ExecuteAsync(CancellationToken stoppingToken)
    {
        try
        {
            await seats.RestoreSeatsAsync(stoppingToken);
            // A saved seat resumes in one attempt, often while Windows is still starting. Hand the
            // auto-start ones that failed to the reconciler, which retries within its own limits.
            if (seats.GetAllSeats().Any(s => s.Status == Shared.Models.SeatStatus.Error))
                reconcile.Request("a saved seat could not resume at startup", includeMissing: false,
                    DateTimeOffset.UtcNow + AutoStartProvisioner.RetryDelay);
            using var timer = new PeriodicTimer(TimeSpan.FromSeconds(5));
            while (await timer.WaitForNextTickAsync(stoppingToken))
                seats.SaveDefinitions();
        }
        catch (OperationCanceledException) when (stoppingToken.IsCancellationRequested) { }
        catch (Exception ex)
        {
            logger.LogError(ex, "Seat restore service stopped unexpectedly");
        }
    }

    public override async Task StopAsync(CancellationToken cancellationToken)
    {
        seats.SaveDefinitions();
        await base.StopAsync(cancellationToken);
    }
}
