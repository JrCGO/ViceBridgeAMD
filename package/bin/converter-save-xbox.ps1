Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()

function Get-Fnv1a64Hex([string]$s) {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($s)
    [uint64]$h = 0xcbf29ce484222325
    [uint64]$prime = 0x100000001b3
    foreach ($b in $bytes) {
        $h = $h -bxor [uint64]$b
        $h = [uint64](([System.Numerics.BigInteger]$h * [System.Numerics.BigInteger]$prime) -band [System.Numerics.BigInteger]::Parse('18446744073709551615'))
    }
    return $h.ToString('x16')
}

function Get-SafeName([string]$s) {
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($s)
    $sb = New-Object System.Text.StringBuilder
    foreach ($b in $bytes) {
        if (($b -ge 65 -and $b -le 90) -or ($b -ge 97 -and $b -le 122) -or ($b -ge 48 -and $b -le 57) -or $b -eq 45 -or $b -eq 95) {
            [void]$sb.Append([char]$b)
        } else {
            [void]$sb.AppendFormat('%{0:X2}', $b)
        }
    }
    $res = $sb.ToString()
    if ($res.Length -gt 32) { $res = $res.Substring(0, 32) }
    return $res
}

function New-ManifestBytes([string]$name, [string]$display, [string[]]$blobs) {
    $ms = New-Object System.IO.MemoryStream
    $bw = New-Object System.IO.BinaryWriter($ms)
    $all = @($name, $display) + $blobs
    foreach ($p in $all) {
        $b = [System.Text.Encoding]::UTF8.GetBytes($p)
        $bw.Write([uint32]$b.Length)
        $bw.Write($b)
    }
    $bw.Flush()
    return $ms.ToArray()
}

function Find-XboxContainers([string]$root) {
    $found = New-Object System.Collections.Generic.List[object]
    if (-not (Test-Path $root)) { return $found }
    $dirs = @((Get-Item $root)) + @(Get-ChildItem -Path $root -Directory -Recurse -ErrorAction SilentlyContinue)
    foreach ($d in $dirs) {
        $files = @(Get-ChildItem -Path $d.FullName -File -ErrorAction SilentlyContinue)
        if ($files.Count -eq 0) { continue }
        $names = $files | ForEach-Object { $_.Name }
        if (($names -contains 'Save Game Data') -or ($names -contains 'Save Game Header')) {
            $found.Add([pscustomobject]@{
                Name  = $d.Name
                Path  = $d.FullName
                Files = $files
            })
        }
    }
    return $found
}

$scriptRoot = Split-Path -Parent (Split-Path -Parent $MyInvocation.MyCommand.Path)
$defaultDst = Join-Path $scriptRoot 'data\7952987A\saves'

$form = New-Object System.Windows.Forms.Form
$form.Text = 'Conversor de Save: Xbox Series X|S -> PC (Larp)'
$form.Size = New-Object System.Drawing.Size(640, 440)
$form.StartPosition = 'CenterScreen'
$form.FormBorderStyle = 'FixedDialog'
$form.MaximizeBox = $false

$lblSrc = New-Object System.Windows.Forms.Label
$lblSrc.Text = 'Pasta do Save do Xbox Series S/X (XBsync):'
$lblSrc.Location = New-Object System.Drawing.Point(16, 15)
$lblSrc.AutoSize = $true
$form.Controls.Add($lblSrc)

$txtSrc = New-Object System.Windows.Forms.TextBox
$txtSrc.Location = New-Object System.Drawing.Point(16, 36)
$txtSrc.Size = New-Object System.Drawing.Size(490, 24)
$form.Controls.Add($txtSrc)

$btnSrc = New-Object System.Windows.Forms.Button
$btnSrc.Text = 'Selecionar...'
$btnSrc.Location = New-Object System.Drawing.Point(514, 34)
$btnSrc.Size = New-Object System.Drawing.Size(96, 26)
$form.Controls.Add($btnSrc)

$lblDst = New-Object System.Windows.Forms.Label
$lblDst.Text = 'Pasta de destino no PC (data\7952987A\saves):'
$lblDst.Location = New-Object System.Drawing.Point(16, 72)
$lblDst.AutoSize = $true
$form.Controls.Add($lblDst)

$txtDst = New-Object System.Windows.Forms.TextBox
$txtDst.Text = $defaultDst
$txtDst.Location = New-Object System.Drawing.Point(16, 93)
$txtDst.Size = New-Object System.Drawing.Size(490, 24)
$form.Controls.Add($txtDst)

$btnDst = New-Object System.Windows.Forms.Button
$btnDst.Text = 'Alterar...'
$btnDst.Location = New-Object System.Drawing.Point(514, 91)
$btnDst.Size = New-Object System.Drawing.Size(96, 26)
$form.Controls.Add($btnDst)

$lblFound = New-Object System.Windows.Forms.Label
$lblFound.Text = 'Containers detectados automaticamente:'
$lblFound.Location = New-Object System.Drawing.Point(16, 130)
$lblFound.AutoSize = $true
$form.Controls.Add($lblFound)

$lst = New-Object System.Windows.Forms.ListBox
$lst.Location = New-Object System.Drawing.Point(16, 152)
$lst.Size = New-Object System.Drawing.Size(594, 185)
$lst.Font = New-Object System.Drawing.Font('Consolas', 9.5)
$form.Controls.Add($lst)

$chkBackup = New-Object System.Windows.Forms.CheckBox
$chkBackup.Text = 'Fazer backup automatico do save atual do PC antes de converter'
$chkBackup.Checked = $true
$chkBackup.Location = New-Object System.Drawing.Point(16, 348)
$chkBackup.AutoSize = $true
$form.Controls.Add($chkBackup)

$btnRun = New-Object System.Windows.Forms.Button
$btnRun.Text = 'Converter Save para PC'
$btnRun.Location = New-Object System.Drawing.Point(430, 344)
$btnRun.Size = New-Object System.Drawing.Size(180, 34)
$btnRun.Enabled = $false
$form.Controls.Add($btnRun)

$script:detected = New-Object System.Collections.Generic.List[object]

function Refresh-Detected {
    $lst.Items.Clear()
    $script:detected = Find-XboxContainers $txtSrc.Text.Trim()
    foreach ($c in $script:detected) {
        $totalKb = [math]::Round((($c.Files | Measure-Object -Property Length -Sum).Sum / 1KB), 1)
        [void]$lst.Items.Add(("{0,-26} ({1} arquivos, {2} KB)" -f $c.Name, $c.Files.Count, $totalKb))
    }
    $btnRun.Enabled = ($script:detected.Count -gt 0)
    if ($script:detected.Count -eq 0 -and $txtSrc.Text.Trim()) {
        [void]$lst.Items.Add('Nenhum container (Save Game Data / Save Game Header) encontrado nesta pasta.')
    }
}

$btnSrc.Add_Click({
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Selecione a pasta do save do Xbox Series S/X'
    if ($txtSrc.Text -and (Test-Path $txtSrc.Text)) { $dlg.SelectedPath = $txtSrc.Text }
    if ($dlg.ShowDialog() -eq 'OK') {
        $txtSrc.Text = $dlg.SelectedPath
        Refresh-Detected
    }
})

$btnDst.Add_Click({
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Selecione a pasta saves do Larp (data\7952987A\saves)'
    if ($txtDst.Text -and (Test-Path $txtDst.Text)) { $dlg.SelectedPath = $txtDst.Text }
    if ($dlg.ShowDialog() -eq 'OK') {
        $txtDst.Text = $dlg.SelectedPath
    }
})

$txtSrc.Add_TextChanged({ Refresh-Detected })

$btnRun.Add_Click({
    try {
        $savesRoot = $txtDst.Text.Trim()
        if (-not $savesRoot) { throw 'Informe a pasta de destino.' }
        if ($chkBackup.Checked -and (Test-Path $savesRoot)) {
            $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
            $bak = "${savesRoot}.bak-${stamp}"
            Copy-Item -Path $savesRoot -Destination $bak -Recurse -Force
        }
        $dstRoot = Join-Path $savesRoot '0009000000000001\00000000-0000-0000-0000-00007952987a'
        if (Test-Path $dstRoot) { Remove-Item -Path $dstRoot -Recurse -Force }
        New-Item -ItemType Directory -Path $dstRoot -Force | Out-Null

        $count = 0
        foreach ($c in $script:detected) {
            $blobNames = @($c.Files | Sort-Object Name | ForEach-Object { $_.Name })
            if (($blobNames -contains 'Save Game Data') -and ($blobNames -contains 'Save Game Header')) {
                $rest = @($blobNames | Where-Object { $_ -ne 'Save Game Data' -and $_ -ne 'Save Game Header' })
                $blobNames = @('Save Game Data', 'Save Game Header') + $rest
            }
            $hash = Get-Fnv1a64Hex $c.Name
            $folder = "$(Get-SafeName $c.Name)~$hash"
            $vdir = Join-Path (Join-Path $dstRoot $folder) 'v1'
            New-Item -ItemType Directory -Path $vdir -Force | Out-Null
            for ($i = 0; $i -lt $blobNames.Count; $i++) {
                Copy-Item -Path (Join-Path $c.Path $blobNames[$i]) -Destination (Join-Path $vdir $i.ToString()) -Force
            }
            $manifestBytes = New-ManifestBytes $c.Name $c.Name $blobNames
            [System.IO.File]::WriteAllBytes((Join-Path $vdir 'manifest'), $manifestBytes)
            $count++
        }

        [System.Windows.Forms.MessageBox]::Show(
            "Conversao concluida com sucesso!`n`nContainers convertidos: $count`nDestino: $dstRoot",
            'Conversor de Save Xbox -> PC',
            [System.Windows.Forms.MessageBoxButtons]::OK,
            [System.Windows.Forms.MessageBoxIcon]::Information
        ) | Out-Null
    } catch {
        [System.Windows.Forms.MessageBox]::Show(
            "Erro ao converter save:`n$($_.Exception.Message)",
            'Erro',
            [System.Windows.Forms.MessageBoxButtons]::OK,
            [System.Windows.Forms.MessageBoxIcon]::Error
        ) | Out-Null
    }
})

[void]$form.ShowDialog()
