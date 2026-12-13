#Requires -RunAsAdministrator
<#
.SYNOPSIS
  Creates a Hyper-V Generation 2 VM for single-node Talos (hybrid mode) and, optionally, a
  firewall rule that lets only that VM reach Ollama on this host.

.DESCRIPTION
  Hybrid mode runs the Kubernetes cluster in this VM and LLM inference on the host GPU.
  The VM gets static memory (Talos does not support Hyper-V dynamic memory), Secure Boot
  off (the Talos ISO is not signed with Microsoft's UEFI CA), no checkpoints, and boots from
  the Talos ISO. Nothing is started on the network until you apply a machine config.

  Run from an elevated PowerShell:
    powershell -ExecutionPolicy Bypass -File .\scripts\hyperv\New-TalosVm.ps1 -IsoPath C:\path\metal-amd64.iso

.PARAMETER OllamaClientIp
  The VM's LAN IP. When set, adds an inbound rule for TCP 11434 that allows only this address.
  Ollama has no authentication, so do not open the port to the whole network.
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory)] [string] $IsoPath,
    [string] $Name = 'talos-vm-01',
    [string] $SwitchName = 'LAB',
    [int]    $CpuCount = 4,
    [long]   $MemoryBytes = 4GB,
    [long]   $DiskBytes = 40GB,          # dynamically expanding: uses only what is written
    [string] $VhdDir = (Join-Path $env:PUBLIC 'Documents\Hyper-V\Virtual Hard Disks'),
    [string] $OllamaClientIp = '192.168.1.21'
)
$ErrorActionPreference = 'Stop'

Write-Host '== Existing VMs ==' -ForegroundColor Cyan
Get-VM | Format-Table Name, State, MemoryAssigned, Uptime -AutoSize

if (-not (Test-Path $IsoPath)) { throw "ISO not found: $IsoPath" }
if (-not (Get-VMSwitch -Name $SwitchName -ErrorAction SilentlyContinue)) {
    throw "Virtual switch '$SwitchName' not found. Create an External switch first (Hyper-V Manager > Virtual Switch Manager)."
}
if (Get-VM -Name $Name -ErrorAction SilentlyContinue) { throw "A VM named '$Name' already exists." }

$vhd = Join-Path $VhdDir "$Name.vhdx"
if (Test-Path $vhd) { throw "Disk already exists: $vhd" }
New-Item -ItemType Directory -Force -Path $VhdDir | Out-Null

Write-Host "== Creating $Name ==" -ForegroundColor Cyan
New-VM -Name $Name -Generation 2 -MemoryStartupBytes $MemoryBytes -NewVHDPath $vhd -NewVHDSizeBytes $DiskBytes -SwitchName $SwitchName | Out-Null
Set-VMMemory -VMName $Name -DynamicMemoryEnabled $false
Set-VMProcessor -VMName $Name -Count $CpuCount
Set-VM -Name $Name -CheckpointType Disabled -AutomaticStartAction Nothing -AutomaticStopAction ShutDown
Set-VMFirmware -VMName $Name -EnableSecureBoot Off
Add-VMDvdDrive -VMName $Name -Path $IsoPath
Set-VMFirmware -VMName $Name -FirstBootDevice (Get-VMDvdDrive -VMName $Name)

if ($OllamaClientIp) {
    $rule = 'Ollama (11434) from Talos VM'
    Get-NetFirewallRule -DisplayName $rule -ErrorAction SilentlyContinue | Remove-NetFirewallRule
    New-NetFirewallRule -DisplayName $rule -Direction Inbound -Protocol TCP -LocalPort 11434 `
        -RemoteAddress $OllamaClientIp -Action Allow -Profile Any | Out-Null
    Write-Host "Firewall: TCP 11434 allowed from $OllamaClientIp only." -ForegroundColor Green
    $broad = Get-NetFirewallApplicationFilter -ErrorAction SilentlyContinue | Where-Object Program -like '*ollama*' |
        Get-NetFirewallRule | Where-Object { $_.Direction -eq 'Inbound' -and $_.Action -eq 'Allow' -and $_.Enabled -eq 'True' }
    if ($broad) {
        Write-Warning 'Other inbound allow rules for Ollama exist and may expose it to the whole network:'
        $broad | Format-Table DisplayName, Profile -AutoSize
    }
}

Start-VM -Name $Name
Write-Host "== $Name started. Open its console (Hyper-V Manager > Connect) to see the maintenance-mode IP. ==" -ForegroundColor Green
Get-VM -Name $Name | Format-Table Name, State, CPUUsage, MemoryAssigned -AutoSize
