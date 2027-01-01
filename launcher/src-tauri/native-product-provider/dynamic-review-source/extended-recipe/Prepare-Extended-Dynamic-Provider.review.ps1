# Source-only Extended Dynamic local setup candidate; exact reviewed wrapper pin. Do not ship or run before independent deterministic build confirmation.
[CmdletBinding()]
param(
 [Parameter(Mandatory)][string]$Workspace,
 [string]$NvidiaSdkRoot,
 [string]$AmdSdkRoot,
 [string]$LocalDlssModel,
 [string]$LocalAmdSrEffect,
 [switch]$AcquireOfficialInputs,
 [switch]$IncludeFsr2x,
 [string]$ClassicRuntimeFsrDir,
 [string]$ClassicRuntimeDlssDir,
 [string]$LocalFsrLoader,
 [string]$LocalFsrEffect
)
$ErrorActionPreference='Stop';Set-StrictMode -Version Latest
$manifestPin='DE6AFBB7CC2F0D123E30C472F97F946A4A067480111BF34FCF12408D5C4E8577'
$toolchainPin='77EBB51DAF3C9667ED530EE0ADF13421E8BB71AA97059D3AF90B1A90ED031279'
$acquisitionPin='C84572E0390DDEF66EDE8F385F9A524D788401B6465F0841E8D64392D0F0F965'
# This local-only recipe has actual deterministic-byte proof, not product activation or redistribution approval.
# No caller argument, environment variable, UI boolean, or receipt may populate these.
if($manifestPin-cnotmatch'^[A-F0-9]{64}$' -or $toolchainPin-cnotmatch'^[A-F0-9]{64}$' -or $acquisitionPin-cnotmatch'^[A-F0-9]{64}$'){throw 'Extended Dynamic Native DLSS setup is not admitted. No build or activation performed.'}
$utf8=[Text.UTF8Encoding]::new($false)
function Hash([string]$p){(Get-FileHash -LiteralPath $p -Algorithm SHA256).Hash}
function Ordinary([string]$p,[bool]$dir=$false){
 $i=Get-Item -LiteralPath $p -Force
 if([bool]$i.PSIsContainer-ne$dir -or ($i.Attributes-band[IO.FileAttributes]::ReparsePoint)){throw 'Unsafe local path'}
 $q=if($dir){$i.Parent}else{$i.Directory}
 while($q){if($q.Attributes-band[IO.FileAttributes]::ReparsePoint){throw 'Aliased local path'};$q=$q.Parent}
}
function Fixed([string]$p){
 if($p-notmatch'^[A-Za-z]:[\\/]' -or $p-match'(^|[\\/])\.\.?(?:[\\/]|$)'){throw 'Choose an ordinary fixed local path'}
 $x=[IO.Path]::GetFullPath($p);if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($x)).DriveType-ne[IO.DriveType]::Fixed){throw 'Choose fixed local storage'}
 Ordinary $x $true;if((Resolve-Path -LiteralPath $x).Path.TrimEnd('\')-ine$x.TrimEnd('\')){throw 'Aliased path'};return $x.TrimEnd('\')
}
function Pin([string]$path,$spec,[bool]$signed=$false){
 Ordinary $path
 if((Hash $path)-ine$spec.sha256 -or (Get-Item -LiteralPath $path).Length-ne$spec.bytes){throw 'Local pinned input mismatch'}
 if($signed){$s=Get-AuthenticodeSignature -LiteralPath $path;if($s.Status-ne'Valid' -or !$s.SignerCertificate.Subject.StartsWith($spec.publisher,[StringComparison]::Ordinal)){throw 'Vendor signature refused'}}
}
function CopyPin([string]$src,[string]$dst,$spec,[bool]$signed=$false){Pin $src $spec $signed;[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($dst))|Out-Null;if(Test-Path -LiteralPath $dst){throw 'Refuse replacement'};[IO.File]::Copy($src,$dst,$false);Pin $src $spec $signed;Pin $dst $spec $signed}
function WriteJson($v,[string]$p){$f=[IO.File]::Open($p,'CreateNew','Write','None');try{$b=$utf8.GetBytes(($v|ConvertTo-Json -Depth 12));$f.Write($b,0,$b.Length);$f.Flush($true)}finally{$f.Dispose()}}
$workspace=Fixed $Workspace
if(!$AcquireOfficialInputs){$nv=Fixed $NvidiaSdkRoot;$amd=Fixed $AmdSdkRoot}else{if($NvidiaSdkRoot -or $AmdSdkRoot -or $LocalDlssModel -or $LocalAmdSrEffect){throw 'Select either official acquisition or existing exact local inputs, not both'}}
# Launcher obtains authoritative workspace/title/owner and held installation lease before starting visible console.
# The standalone helper cannot infer entitlement or activate a renderer. Launcher must revalidate after exit.
foreach($n in @('reborn-enginehook-workspace.json','reborn-enginehook-prepared.json')){Ordinary (Join-Path $workspace $n)}
$manifestPath=Join-Path $PSScriptRoot 'recipe-manifest.json'
$toolchainPath=Join-Path $PSScriptRoot 'admitted-build-toolchain.json'
$acquisitionPath=Join-Path $PSScriptRoot 'official-acquisitions.json'
Ordinary $acquisitionPath;if((Hash $acquisitionPath)-cne$acquisitionPin){throw 'Official acquisition roster mismatch'}
$acq=Get-Content -LiteralPath $acquisitionPath -Raw|ConvertFrom-Json
Ordinary $manifestPath;Ordinary $toolchainPath
if((Hash $manifestPath)-cne$manifestPin -or (Hash $toolchainPath)-cne$toolchainPin){throw 'Reviewed source/toolchain manifest identity mismatch'}
$m=Get-Content -LiteralPath $manifestPath -Raw|ConvertFrom-Json
$t=Get-Content -LiteralPath $toolchainPath -Raw|ConvertFrom-Json
if(!$m.sourceOnly -or !$m.localUseOnly -or $m.recipeFiles.Count-ne8 -or $m.sdkInputs.Count-ne12 -or $m.recipeId-cnotmatch'^distinct-sr-v2-extended-dynamic-d19541$' -or $t.actualPairIdentical-ne$true){throw 'Source/toolchain admission mismatch'}
foreach($row in $m.recipeFiles){Pin (Join-Path (Join-Path $PSScriptRoot 'recipe') $row.path) $row}
if($acq.schemaVersion-ne1 -or $acq.acquisitions.Count-ne17 -or $acq.nvidiaCommit-cne$m.nvidiaCommit -or $acq.amdCommit-cne$m.amdCommit -or $acq.nvidiaLicenseSha256-ine$m.nvidiaLicenseSha256 -or $acq.nvidiaLicenseUrl-cne$m.nvidiaLicenseUrl -or $acq.amdLicenseUrl-cne$m.amdLicenseUrl){throw 'Official acquisition scope differs'}
if(!$AcquireOfficialInputs){foreach($row in $m.sdkInputs){$sdk=if($row.family-ceq'nvidia'){$nv}elseif($row.family-ceq'amd'){$amd}else{throw 'Unreviewed SDK family'};Pin (Join-Path $sdk $row.path) $row};Pin $LocalDlssModel $m.model $true;Pin $LocalAmdSrEffect $m.srEffect $true;if($IncludeFsr2x){Pin $LocalFsrLoader $m.fgLoader $true;Pin $LocalFsrEffect $m.fgEffect $true}}elseif($LocalFsrLoader -or $LocalFsrEffect){throw 'Choose official acquisition or exact local sources, not both'}
if(!$IncludeFsr2x -and ($LocalFsrLoader -or $LocalFsrEffect)){throw 'Unexpected FSR frame generation input'}
Write-Host 'Review official SDK terms personally and use only your own licensed local inputs. No SDK, model or wrapper is distributed or automatically licensed.'
Write-Host ('NVIDIA terms: '+$m.nvidiaLicenseUrl);if(!$AcquireOfficialInputs){Write-Host ('Local exact NVIDIA terms: '+(Join-Path $nv 'LICENSE.txt'))};Write-Host ('AMD terms: '+$m.amdLicenseUrl)
if($AcquireOfficialInputs){Write-Host 'After personal consent, acquire exact official files to this computer, reusing matching signed Classic runtime components where possible. SR approximately 120 MB; optional FSR 2x adds about 30 MB. Nothing is bundled.'}
if($IncludeFsr2x){Write-Host 'Optional FSR 2x signed files only; no support or activation inferred by installation.'}
if($Host.Name-ne'ConsoleHost' -or [Console]::IsInputRedirected -or ![Environment]::UserInteractive){throw 'Personal interactive console consent required; no redirected input'}
Write-Host 'Only an adult or authorized guardian/organization representative may accept. The software cannot accept for you. This is local use only, no redistribution.'
if((Read-Host 'Type I ACCEPT LOCAL TERMS to compile the local Extended Dynamic (Ultra Quality and DLAA) recipe and stage your licensed inputs')-cne'I ACCEPT LOCAL TERMS'){Write-Host 'Cancelled without building or writing';exit 0}
$providers=Join-Path $workspace 'local-providers';$dest=Join-Path $providers 'distinct-sr-v2-extended-dynamic-d19541'
if(Test-Path -LiteralPath $providers){Ordinary $providers $true}
if(Test-Path -LiteralPath $dest){throw 'This exact versioned Extended Dynamic provider already exists; preserve it and resolve through launcher verification'}
if([IO.DriveInfo]::new([IO.Path]::GetPathRoot($workspace)).AvailableFreeSpace-lt1GB){throw 'At least 1 GiB free local storage required'}
# The toolchain roster has neutral logical roots mapped to the user's exact installed reviewed MSVC/Windows SDK versions.
# Do not install compilers automatically. Use vswhere, verify Microsoft signature and exact admitted toolchain files.
$vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe';Ordinary $vswhere
if((Get-AuthenticodeSignature -LiteralPath $vswhere).Status-ne'Valid'){throw 'Invalid VS locator'}
$vsRoot=(& $vswhere -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath | Select-Object -First 1)
if(!$vsRoot){throw 'Install the exact official Visual Studio C++ Build Tools version first'};$vsRoot=Fixed $vsRoot
$tool=Join-Path $vsRoot 'VC\Tools\MSVC\14.44.35207'
$bin=Join-Path $tool 'bin\Hostx64\x64'
$winKits=Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10'
foreach($spec in $t.files){
 $base=switch -CaseSensitive ($spec.root){'msvc'{$tool};'win-sdk'{$winKits};default{throw 'Unknown admitted toolchain root'}}
 if($spec.path-match'(^|[\\/])\.\.?(?:[\\/]|$)' -or [IO.Path]::IsPathRooted($spec.path)){throw 'Unsafe toolchain pin path'}
 Pin (Join-Path $base $spec.path) $spec
}
$cl=Join-Path $bin 'cl.exe';$link=Join-Path $bin 'link.exe'
foreach($exe in @($cl,$link)){if((Get-AuthenticodeSignature -LiteralPath $exe).Status-ne'Valid'){throw 'Invalid compiler signer'}}
# Sanitized process-only environment, not system settings.
Get-ChildItem Env:|Where-Object {$_.Name-match '^(REBORN_|VISE_|ENGINEHOOK_|SL_|NVSDK_|NGX_|CL$|_CL_$|LINK$|_LINK_$|CC$|CXX$|CFLAGS$|CXXFLAGS$)'}|ForEach-Object{[Environment]::SetEnvironmentVariable($_.Name,$null,'Process')}
Import-Module (Join-Path $vsRoot 'Common7\Tools\Microsoft.VisualStudio.DevShell.dll');$env:VSCMD_SKIP_SENDTELEMETRY='1'
Enter-VsDevShell -VsInstallPath $vsRoot -SkipAutomaticLocation -DevCmdArguments '-no_logo -arch=x64 -host_arch=x64 -winsdk=10.0.26100.0 -vcvars_ver=14.44'
if((Get-Command cl.exe).Source-ine$cl -or (Get-Command link.exe).Source-ine$link -or $env:VCToolsVersion-ne'14.44.35207' -or $env:WindowsSDKVersion.TrimEnd('\')-ne'10.0.26100.0' -or $env:VSCMD_ARG_TGT_ARCH-ne'x64'){throw 'Reviewed compiler environment differs'}
if(!(Test-Path -LiteralPath $providers)){[IO.Directory]::CreateDirectory($providers)|Out-Null}
Ordinary $providers $true
if($AcquireOfficialInputs){
 Add-Type -AssemblyName System.Net.Http
 $acquire=Join-Path $providers ('acquire-'+[Guid]::NewGuid().ToString('N'));[IO.Directory]::CreateDirectory($acquire)|Out-Null
 $handler=[System.Net.Http.HttpClientHandler]::new();$handler.AllowAutoRedirect=$false;$handler.UseCookies=$false;$handler.UseDefaultCredentials=$false
 $client=[System.Net.Http.HttpClient]::new($handler);$client.Timeout=[TimeSpan]::FromSeconds(180)
 $seen=[System.Collections.Generic.HashSet[string]]::new([StringComparer]::OrdinalIgnoreCase)
 try{
  foreach($row in $acq.acquisitions){
   if($row.relativePath.StartsWith('fg/',[StringComparison]::Ordinal) -and !$IncludeFsr2x){continue}
   if(!$seen.Add([string]$row.relativePath) -or $row.relativePath-notmatch'^(sdk/(nvidia|amd)/|runtime/|fg/)[A-Za-z0-9_./-]+$' -or $row.relativePath-match'(^|/)\.\.?(?:/|$)' -or $row.maxBytes-lt1 -or $row.maxBytes-gt100MB -or $row.sha256-cnotmatch'^[A-F0-9]{64}$'){throw 'Unsafe acquisition row'}
   $prefix=if($row.publisher-ceq'NVIDIA'){'https://github.com/NVIDIA/DLSS/raw/'+$m.nvidiaCommit+'/'}elseif($row.publisher-ceq'AMD'){'https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/raw/'+$m.amdCommit+'/'}else{throw 'Unknown publisher'}
   if(!$row.url.StartsWith($prefix,[StringComparison]::Ordinal)){throw 'Unreviewed official URL'}
   # Only controller-supplied canonical Classic runtime locations; still verify exact signed bytes. Missing/mismatch falls back to official acquisition.
   $reuseSpec=$null;$reuseRoot=$null
   if($row.relativePath-eq('runtime/'+$m.model.name)){$reuseSpec=$m.model;$reuseRoot=$ClassicRuntimeDlssDir}
   elseif($row.relativePath-eq('runtime/'+$m.srEffect.name)){$reuseSpec=$m.srEffect;$reuseRoot=$ClassicRuntimeFsrDir}
   elseif($row.relativePath-eq('fg/'+$m.fgLoader.name)){$reuseSpec=$m.fgLoader;$reuseRoot=$ClassicRuntimeFsrDir}
   elseif($row.relativePath-eq('fg/'+$m.fgEffect.name)){$reuseSpec=$m.fgEffect;$reuseRoot=$ClassicRuntimeFsrDir}
   if($reuseSpec -and $reuseRoot -and (Test-Path -LiteralPath $reuseRoot -PathType Container)){
     $reuseRoot=Fixed $reuseRoot;$candidate=Join-Path $reuseRoot $reuseSpec.name
     if(Test-Path -LiteralPath $candidate -PathType Leaf){$ok=$false;try{Pin $candidate $reuseSpec $true;$ok=$true}catch{}
       if($ok){CopyPin $candidate (Join-Path $acquire $row.relativePath) $reuseSpec $true;Write-Host ('Reused exact signed locally installed '+$row.relativePath);continue}
     }
   }
   $uri=[Uri]$row.url;$response=$null;$cts=[Threading.CancellationTokenSource]::new([TimeSpan]::FromSeconds(180))
   try{
    for($redirects=0;$redirects-le5;$redirects++){
     if($uri.Scheme-ne'https' -or !$uri.IsDefaultPort -or $uri.UserInfo -or $uri.Host-notin @('github.com','raw.githubusercontent.com','media.githubusercontent.com','objects.githubusercontent.com','release-assets.githubusercontent.com')){throw 'Unreviewed redirect host'}
     $response=$client.GetAsync($uri,[System.Net.Http.HttpCompletionOption]::ResponseHeadersRead,$cts.Token).GetAwaiter().GetResult()
     if([int]$response.StatusCode-in @(301,302,303,307,308)){
      if($redirects-eq5 -or !$response.Headers.Location){throw 'Download redirect refused'}
      $uri=[Uri]::new($uri,$response.Headers.Location);$response.Dispose();$response=$null;continue
     }
     if([int]$response.StatusCode-ne200){throw 'Official acquisition failed; select exact local files instead'}
     break
    }
    if($null-eq$response){throw 'No official response'}
    if($null-ne$response.Content.Headers.ContentLength -and ($response.Content.Headers.ContentLength-gt$row.maxBytes -or ($null-ne$row.bytes -and $response.Content.Headers.ContentLength-ne$row.bytes))){throw 'Official file length mismatch'}
    $target=Join-Path $acquire $row.relativePath;[IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($target))|Out-Null;Ordinary ([IO.Path]::GetDirectoryName($target)) $true
    $part=$target+'.part';$file=[IO.File]::Open($part,'CreateNew','Write','None');$stream=$response.Content.ReadAsStreamAsync().GetAwaiter().GetResult();$buf=[byte[]]::new(65536);$total=[long]0
    try{do{$count=$stream.ReadAsync($buf,0,$buf.Length,$cts.Token).GetAwaiter().GetResult();$total+=$count;if($total-gt$row.maxBytes){throw 'Bounded acquisition exceeded'};if($count){$file.Write($buf,0,$count)}}while($count-gt0);$file.Flush($true)}finally{$stream.Dispose();$file.Dispose()}
    if($total-lt1 -or ($null-ne$row.bytes -and $total-ne$row.bytes) -or (Hash $part)-cne$row.sha256){throw 'Official acquisition digest mismatch'}
    # Verify PE signer after isolated exact-digest rename to intended DLL filename; no vendor loading.
    [IO.File]::Move($part,$target);Ordinary $target
    if((Hash $target)-cne$row.sha256){throw 'Downloaded file changed during isolated rename'}
    if($row.signer){$signature=Get-AuthenticodeSignature -LiteralPath $target;if($signature.Status-ne'Valid' -or !$signature.SignerCertificate.Subject.StartsWith(('CN='+$row.signer),[StringComparison]::Ordinal)){throw 'Downloaded signed vendor identity refused'}}
    Write-Host ('Verified official input: '+$row.relativePath)
   }finally{if($response){$response.Dispose()};$cts.Dispose()}
  }
 }finally{$client.Dispose();$handler.Dispose()}
 $nv=Fixed (Join-Path $acquire 'sdk/nvidia');$amd=Fixed (Join-Path $acquire 'sdk/amd');$LocalDlssModel=Join-Path $acquire ('runtime/'+$m.model.name);$LocalAmdSrEffect=Join-Path $acquire ('runtime/'+$m.srEffect.name)
 foreach($row in $m.sdkInputs){$sdk=if($row.family-ceq'nvidia'){$nv}else{$amd};Pin (Join-Path $sdk $row.path) $row}
 Pin $LocalDlssModel $m.model $true;Pin $LocalAmdSrEffect $m.srEffect $true
 if($IncludeFsr2x){$LocalFsrLoader=Join-Path $acquire ('fg/'+$m.fgLoader.name);$LocalFsrEffect=Join-Path $acquire ('fg/'+$m.fgEffect.name);Pin $LocalFsrLoader $m.fgLoader $true;Pin $LocalFsrEffect $m.fgEffect $true}
}
$incoming=Join-Path $providers ('incoming-'+[Guid]::NewGuid().ToString('N'));[IO.Directory]::CreateDirectory($incoming)|Out-Null
$build=Join-Path $providers ('build-'+[Guid]::NewGuid().ToString('N'));[IO.Directory]::CreateDirectory($build)|Out-Null
# Build logs and intermediates deliberately remain in separate local review path, never admitted provider tree.
$env:TEMP=Join-Path $build 'temp';[IO.Directory]::CreateDirectory($env:TEMP)|Out-Null;$env:TMP=$env:TEMP
try{
 CopyPin $manifestPath (Join-Path $incoming 'recipe-manifest.json') ([pscustomobject]@{bytes=(Get-Item -LiteralPath $manifestPath).Length;sha256=$manifestPin})
 foreach($row in $m.recipeFiles){$src=Join-Path (Join-Path $PSScriptRoot 'recipe') $row.path;CopyPin $src (Join-Path $incoming ('recipe/'+$row.path)) $row;CopyPin $src (Join-Path $build ('recipe/'+$row.path)) $row}
 foreach($row in $m.sdkInputs){$sdk=if($row.family-ceq'nvidia'){$nv}else{$amd};$src=Join-Path $sdk $row.path;$rel='sdk/'+$row.family+'/'+$row.path;CopyPin $src (Join-Path $incoming $rel) $row;CopyPin $src (Join-Path $build $rel) $row}
 Push-Location -LiteralPath $build
 try{
  # The ordinary launcher owns the console and descendants in bounded process job (no detached helper); fixed argument arrays only.
  & $cl /nologo /std:c++17 /EHsc /MD /O2 /Brepro /c /Fo:provider.obj /I (Join-Path $build 'sdk\amd\api\include') /I (Join-Path $build 'sdk\amd\upscalers\include') /I (Join-Path $build 'sdk\nvidia\include') /I recipe 'recipe\provider-sdk-path-compat.cpp' *> provider.log
  if($LASTEXITCODE-ne0){throw 'Extended Dynamic local provider compile failed'}
  & $cl /nologo /std:c++17 /EHsc /MD /O2 /Brepro /c /Fo:marker.obj 'recipe\distinct_sr_identity.cpp' *> marker.log
  if($LASTEXITCODE-ne0){throw 'Local marker compile failed'}
  & $link /nologo /dll /Brepro /out:reborn_native_dlss_sr_dx12.dll /implib:distinct_sr.lib provider.obj marker.obj (Join-Path $build 'sdk\nvidia\lib\Windows_x86_64\x64\nvsdk_ngx_d.lib') d3d12.lib dxgi.lib advapi32.lib user32.lib *> link.log
  if($LASTEXITCODE-ne0){throw 'Extended Dynamic local provider link failed'}
  if((Get-Content -LiteralPath provider.log,marker.log,link.log -Raw)-match '(?im)warning\s+(?:D9002|LNK4044)'){throw 'Tool ignored reviewed compiler argument'}
  Pin (Join-Path $build $m.reviewedWrapper.name) $m.reviewedWrapper
 }finally{Pop-Location}
 # Exact output already independently admitted by SHA/length; launcher verifier also checks BLAKE3 receipt, and host checks actual wrapper BLAKE3 before use.
 CopyPin (Join-Path $build $m.reviewedWrapper.name) (Join-Path $incoming ('sr/'+$m.reviewedWrapper.name)) $m.reviewedWrapper
 CopyPin $LocalDlssModel (Join-Path $incoming ('sr/'+$m.model.name)) $m.model $true
 CopyPin $LocalAmdSrEffect (Join-Path $incoming ('sr/'+$m.srEffect.name)) $m.srEffect $true
 if($IncludeFsr2x){CopyPin $LocalFsrLoader (Join-Path $incoming ('fg/'+$m.fgLoader.name)) $m.fgLoader $true;CopyPin $LocalFsrEffect (Join-Path $incoming ('fg/'+$m.fgEffect.name)) $m.fgEffect $true}
 [IO.Directory]::CreateDirectory((Join-Path $incoming 'sr\ngx-data'))|Out-Null
 $consent=[ordered]@{schemaVersion=1;recipeSha256=$manifestPin;recipeId=$m.recipeId;nvidiaCommit=$m.nvidiaCommit;amdCommit=$m.amdCommit;nvidiaLicenseSha256=$m.nvidiaLicenseSha256;nvidiaLicenseUrl=$m.nvidiaLicenseUrl;amdLicenseUrl=$m.amdLicenseUrl;userAttested=$true;localUseOnly=$true;mayRedistribute=$false}
 WriteJson $consent (Join-Path $incoming 'consent.json')
 $receipt=[ordered]@{schemaVersion=1;recipeSha256=$manifestPin;recipeId=$m.recipeId;consentSha256=Hash (Join-Path $incoming 'consent.json');wrapperSha256=$m.reviewedWrapper.sha256;wrapperBlake3=$m.reviewedWrapper.blake3;wrapperBytes=$m.reviewedWrapper.bytes;effectSha256=$m.srEffect.sha256;effectBlake3=$m.srEffect.blake3;effectBytes=$m.srEffect.bytes;modelSha256=$m.model.sha256;modelBytes=$m.model.bytes;fgInstalled=[bool]$IncludeFsr2x;fgLoaderSha256=if($IncludeFsr2x){$m.fgLoader.sha256}else{$null};fgEffectSha256=if($IncludeFsr2x){$m.fgEffect.sha256}else{$null}}
 WriteJson $receipt (Join-Path $incoming 'setup-receipt.json')
 foreach($row in $m.recipeFiles){Pin (Join-Path $incoming ('recipe/'+$row.path)) $row};foreach($row in $m.sdkInputs){Pin (Join-Path $incoming ('sdk/'+$row.family+'/'+$row.path)) $row}
 foreach($row in @($m.reviewedWrapper,$m.model,$m.srEffect)){Pin (Join-Path $incoming ('sr/'+$row.name)) $row ($row.name-ne$m.reviewedWrapper.name)}
 if($IncludeFsr2x){foreach($row in @($m.fgLoader,$m.fgEffect)){Pin (Join-Path $incoming ('fg/'+$row.name)) $row $true}}
 foreach($row in $t.files){$base=if($row.root-eq'msvc'){$tool}else{$winKits};Pin (Join-Path $base $row.path) $row}
 Ordinary $providers $true
 if(Test-Path -LiteralPath $dest){throw 'Provider destination appeared; do not overwrite'}
 [IO.Directory]::Move($incoming,$dest)
 Write-Host 'Licensed local files built and staged with exact reviewed hashes. No GPU or product approval inferred; launcher must independently verify before Play. Do not redistribute.'
}catch{Write-Error 'Local preparation refused; partial isolated folders are preserved; no provider activation.';exit 1}
