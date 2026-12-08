param(
    [Parameter(Mandatory=$true)][string]$OptPath,
    [Parameter(Mandatory=$true)][string]$SetPath,
    [Parameter(Mandatory=$true)][string]$Xess,
    [Parameter(Mandatory=$true)][string]$Fg,
    [Parameter(Mandatory=$true)][string]$Gen,
    [string]$Resolution = '',
    [string]$FrameRate = '',
    [string]$UpscalerMode = ''
)

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

function Set-IniKey([string]$path, [string]$key, [string]$val) {
    if (-not (Test-Path $path)) { return }
    $lines = [System.IO.File]::ReadAllLines($path)
    $found = $false
    $out = New-Object System.Collections.Generic.List[string]
    foreach ($l in $lines) {
        if ($l -match ('^\s*' + [regex]::Escape($key) + '\s*=')) {
            if (-not $found) {
                $out.Add("$key = $val")
                $found = $true
            }
        } else {
            $out.Add($l)
        }
    }
    if (-not $found) {
        $out.Add("$key = $val")
    }
    [System.IO.File]::WriteAllLines($path, $out, $utf8NoBom)
}

Set-IniKey $OptPath 'xess_fg' $Xess
Set-IniKey $SetPath 'frame_generation' $Fg
Set-IniKey $SetPath 'frame_generator' $Gen
if ($Resolution)   { Set-IniKey $SetPath 'resolution' $Resolution }
if ($FrameRate)    { Set-IniKey $SetPath 'frame_rate' $FrameRate }
if ($UpscalerMode) { Set-IniKey $SetPath 'upscaler_mode' $UpscalerMode }
