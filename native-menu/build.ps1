[CmdletBinding()]
param(
    [string]$Source = 'target/vise-ui-ref',
    [string]$Build = 'target/vise-native',
    [Parameter(Mandatory)][string]$Destination,
    [string]$ImGuiSource,
    [ValidateRange(1, 2)][int]$Jobs = 2
)
$ErrorActionPreference = 'Stop'
$pin = 'f7af7c8d46e415b46e5e8013a2dcfb96a3d71090'
if ((git -C $Source rev-parse HEAD) -ne $pin) { throw "Expected VISE $pin" }
if (Test-Path -LiteralPath $Destination) { throw 'Use a new staging folder for the native runtime.' }
$menuPatch = Join-Path $PSScriptRoot 'vise-menu.patch'
git -C $Source apply --reverse --check --quiet $menuPatch
if ($LASTEXITCODE) {
    git -C $Source apply $menuPatch
    if ($LASTEXITCODE) { throw 'Cannot apply the Reborn native menu patch to VISE.' }
}
$options = @('-DVISE_RELEASE_VERSION=1.2.2', '-DVISE_BUILD_CORE=ON',
    '-DVISE_BUILD_ADAPTERS=ON', '-DVISE_BUILD_MENU_PLUGIN=OFF')
if ($ImGuiSource) {
    $options += "-DFETCHCONTENT_SOURCE_DIR_VISE_IMGUI=$((Resolve-Path -LiteralPath $ImGuiSource).Path)"
}
cmake -S $Source -B $Build -G Ninja -DCMAKE_BUILD_TYPE=Release @options
if ($LASTEXITCODE) { throw 'VISE configuration failed' }
cmake --build $Build --target vise_core_dll vise_adapter_xinput1_4 --parallel $Jobs
if ($LASTEXITCODE) { throw 'VISE build failed' }
$plugin = Join-Path $Build 'reborn-settings.asi'
$compilerOptions = @('/nologo', '/std:c++20', '/EHsc', '/O2', '/MT', '/LD',
    "/I$Source/sdk/include", "/I$Source/core/include", (Join-Path $PSScriptRoot 'reborn.cpp'),
    "/Fo:$Build/reborn-settings.obj", '/link', "/OUT:$plugin", "/IMPLIB:$Build/reborn-settings.lib")
cl @compilerOptions
if ($LASTEXITCODE) { throw 'Native menu build failed' }
New-Item -ItemType Directory -Path "$Destination/plugins","$Destination/profiles","$Destination/licenses" -Force | Out-Null
Copy-Item "$Build/core/vise_core.dll","$Build/adapters/xinput1_4/xinput1_4.dll" -Destination $Destination
Copy-Item $plugin "$Destination/plugins"
Copy-Item "$Source/profiles/1.0.2.1.json","$Source/profiles/natives.1.0.2.1.json" "$Destination/profiles"
Copy-Item "$Source/LICENSE" "$Destination/licenses/VISE.txt"
Copy-Item (Join-Path $PSScriptRoot 'vise.ini') $Destination
