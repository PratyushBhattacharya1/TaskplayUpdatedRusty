# Build the two local Windows media sessions. No applications are started here.
$ErrorActionPreference = 'Stop'
$tools = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$csc = & $tools -latest -products '*' -find 'MSBuild\**\Bin\Roslyn\csc.exe' | Select-Object -First 1
$metadata = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\UnionMetadata\10.*\Windows.winmd" |
    Where-Object { [version]$_.Directory.Name -ge [version]'10.0.17763.0' } |
    Sort-Object { [version]$_.Directory.Name } -Descending | Select-Object -First 1
if (!$csc -or !$metadata) { throw 'Install MSBuild with Roslyn and Windows SDK 17763 or later.' }

$runtime = "$env:WINDIR\Microsoft.NET\Framework64\v4.0.30319"
$refs = "${env:ProgramFiles(x86)}\Reference Assemblies\Microsoft\Framework\.NETFramework\v4.7.2\Facades"
$bench = [IO.Path]::GetFullPath("$PSScriptRoot\..\..\target\bench")
$out = "$bench\sources"
New-Item -ItemType Directory -Force $out | Out-Null
& $csc /nologo /platform:x64 "/r:$runtime\System.Runtime.WindowsRuntime.dll" `
    "/r:$runtime\System.Runtime.InteropServices.WindowsRuntime.dll" "/r:$refs\System.Runtime.dll" `
    "/r:$($metadata.FullName)" "/out:$out\Alpha.exe" "$PSScriptRoot\Player.cs"
if ($LASTEXITCODE) { throw 'Fixture compilation failed.' }
Copy-Item -LiteralPath "$out\Alpha.exe" -Destination "$out\Beta.exe" -Force

# RIFF PCM, mono 16 kHz, 16 bits per sample, two minutes of zeros.
$size = 16000 * 2 * 120
$wav = [IO.BinaryWriter]::new([IO.File]::Create("$bench\silence.wav"))
try {
    $wav.Write([Text.Encoding]::ASCII.GetBytes('RIFF'))
    $wav.Write([int]($size + 36))
    $wav.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
    $wav.Write([int]16)
    $wav.Write([int16]1)
    $wav.Write([int16]1)
    $wav.Write([int]16000)
    $wav.Write([int]32000)
    $wav.Write([int16]2)
    $wav.Write([int16]16)
    $wav.Write([Text.Encoding]::ASCII.GetBytes('data'))
    $wav.Write([int]$size)
    $wav.Write([byte[]]::new($size))
} finally {
    $wav.Dispose()
}
