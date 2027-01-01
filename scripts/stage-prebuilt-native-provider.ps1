[CmdletBinding()]
param(
    [Parameter(Mandatory)][string]$Adapter,
    [Parameter(Mandatory)][string]$NvidiaLicense,
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
# Local staging only. This script does not grant redistribution rights,
# accept terms, publish a package, or copy vendor models / SDK tools.
function Assert-Ordinary([string]$Path) {
    $item = Get-Item -LiteralPath $Path -Force
    if (($item.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
        throw 'Redirected source or destination refused'
    }
    $parent = if ($item.PSIsContainer) { $item.Parent } else { $item.Directory }
    while ($null -ne $parent) {
        if (($parent.Attributes -band [IO.FileAttributes]::ReparsePoint) -ne 0) {
            throw 'Redirected ancestor refused'
        }
        $parent = $parent.Parent
    }
    return $item
}
function Assert-Exact([string]$File,[long]$Bytes,[string]$Sha) {
    $item = Assert-Ordinary $File
    if ($item.PSIsContainer -or $item.Length -ne $Bytes -or (Get-FileHash -LiteralPath $item.FullName -Algorithm SHA256).Hash -ne $Sha) {
        throw "Unexpected component bytes: $($item.Name)"
    }
    return $item.FullName
}
$code = Join-Path (Split-Path -Parent $PSScriptRoot) 'launcher/src-tauri/native-product-provider'
$rows = @(
    @{source=$Adapter;name='reborn_native_dlss_sr_dx12.dll';n=119296;sha='0663FF787B97BE9EE2AFDDED9ED41CB0B649B2018AE05440F184018FD45260D7'},
    @{source=$NvidiaLicense;name='NVIDIA-LICENSE.txt';n=26620;sha='D4216E39EBEF5F9B50A6712EBB37BEEB5379862A67733A9999C651F21592AAF0'},
    @{source=(Join-Path $code 'prebuilt-NOTICE.txt');name='NOTICE.txt';n=1013;sha='7170E58BBC1551F573E107ED4ED0DBC1C9298E6E223A10ACA70C91BD8627A261'},
    @{source=(Join-Path $code 'prebuilt-delivery-v1.json');name='prebuilt-delivery-v1.json';n=1222;sha='8B508B15E39C9423309D06495563AA853D24476345557FCBAB2013BEC35085B3'}
)
$dir = Assert-Ordinary $Destination
if (!$dir.PSIsContainer) { throw 'Choose an existing isolated package staging directory' }
$root = $dir.FullName
$target = Join-Path $root 'native-provider-adapter'
if (Test-Path -LiteralPath $target) { throw 'Existing component directory is preserved; choose fresh staging' }
foreach ($row in $rows) { $row.source = Assert-Exact $row.source $row.n $row.sha }
New-Item -ItemType Directory -Path $target | Out-Null
foreach ($row in $rows) {
    $out = Join-Path $target $row.name
    Copy-Item -LiteralPath $row.source -Destination $out
    [void](Assert-Exact $out $row.n $row.sha)
}
if (@(Get-ChildItem -LiteralPath $target -Force).Count -ne 4) { throw 'Unexpected component inventory' }
Write-Output 'Exact four-file component staged locally. No vendor runtime/model/SDK toolchain or distribution action.'
