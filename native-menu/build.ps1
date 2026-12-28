[CmdletBinding()]
param(
    [string]$Source = 'target/vise-ui-ref',
    [string]$Build = 'target/vise-native',
    [Parameter(Mandatory)][string]$Destination
)
$ErrorActionPreference = 'Stop'
$pin = 'fa5e3fc5b0739e554db926a3670884bd28c787e4'
if ((git -C $Source rev-parse HEAD) -ne $pin) { throw "Expected VISE $pin" }
if (Test-Path $Destination) { throw 'Use a new staging folder for the native runtime.' }
$menuPatch = Join-Path $PSScriptRoot 'vise-menu.patch'
git -C $Source apply --reverse --check --quiet $menuPatch
if ($LASTEXITCODE) {
    git -C $Source apply $menuPatch
    if ($LASTEXITCODE) { throw 'Cannot apply the native menu icon patch to VISE.' }
}
cmake -S $Source -B $Build -G Ninja -DCMAKE_BUILD_TYPE=Release -DVISE_BUILD_CORE=ON -DVISE_BUILD_ADAPTERS=ON -DVISE_BUILD_MENU_PLUGIN=OFF
if ($LASTEXITCODE) { throw 'VISE configuration failed' }
cmake --build $Build --target vise_core.dll xinput1_4.dll -j 6
if ($LASTEXITCODE) { throw 'VISE build failed' }
cl /nologo /std:c++20 /EHsc /O2 /MT /LD "/I$Source/sdk/include" "/I$Source/core/include" native-menu/reborn.cpp /Fo:target/reborn-settings.obj /link /OUT:target/reborn-settings.asi /IMPLIB:target/reborn-settings.lib
if ($LASTEXITCODE) { throw 'Native menu build failed' }
New-Item -ItemType Directory -Path "$Destination/plugins","$Destination/profiles","$Destination/licenses" -Force | Out-Null
Copy-Item "$Build/core/vise_core.dll","$Build/adapters/xinput1_4/xinput1_4.dll" -Destination $Destination
Copy-Item target/reborn-settings.asi "$Destination/plugins"
Copy-Item "$Source/profiles/1.0.2.1.json","$Source/profiles/natives.1.0.2.1.json" "$Destination/profiles"
Copy-Item "$Source/LICENSE" "$Destination/licenses/VISE.txt"
Copy-Item native-menu/vise.ini $Destination
