# Used by start.cmd and stop.cmd. (Made by Subspace Eternal.)
param([string]$what)
$here = $PSScriptRoot
$name = "Subspace Eternal server @TAG@"
$program = Join-Path $here "subspace-eternal-server.exe"
$ask = Join-Path $here "stop.txt"

function Mine {
    Get-Process -Name "subspace-eternal-server" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $program }
}

function Stop-It {
    if (Mine) {
        # It says goodbye to everybody and saves the records.
        Set-Content -LiteralPath $ask -Value "stop"
        for ($i = 0; $i -lt 30 -and (Mine); $i++) { Start-Sleep -Seconds 1 }
        Mine | Stop-Process -Force
        Remove-Item -LiteralPath $ask -ErrorAction SilentlyContinue
    }
    if (Get-ScheduledTask -TaskName $name -ErrorAction SilentlyContinue) {
        Unregister-ScheduledTask -TaskName $name -Confirm:$false
    }
}

Stop-It
if ($what -eq "stop") {
    Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    Write-Host "It is stopped. To start it again: start.cmd"
    exit 0
}
$action = New-ScheduledTaskAction -Execute ('"' + $program + '"') -WorkingDirectory $here
$when = New-ScheduledTaskTrigger -AtStartup
$who = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -LogonType S4U -RunLevel Limited
$how = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -RestartCount 999 -RestartInterval (New-TimeSpan -Minutes 1) -MultipleInstances IgnoreNew
$made = Register-ScheduledTask -TaskName $name -Action $action -Trigger $when -Principal $who -Settings $how -Force -ErrorAction Stop
if (-not (Get-NetFirewallRule -DisplayName $name -ErrorAction SilentlyContinue)) {
    $rule = New-NetFirewallRule -DisplayName $name -Direction Inbound -Program $program -Protocol UDP -Action Allow
}
$status = Join-Path $here "status.txt"
Remove-Item -LiteralPath $status -ErrorAction SilentlyContinue
Start-ScheduledTask -TaskName $name
for ($i = 0; $i -lt 60 -and -not (Test-Path -LiteralPath $status); $i++) { Start-Sleep -Seconds 1 }
if ((Mine) -and (Select-String -LiteralPath $status -Pattern " runs on port " -Quiet)) {
    Write-Host "It runs, and starts by itself with this computer. To stop it: stop.cmd"
    exit 0
}
Write-Host "It doesn't run yet. This is what it says:"
& $program --last
exit 1
