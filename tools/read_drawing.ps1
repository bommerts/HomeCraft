# Native Windows decoders. Only read the selected input. Emit bytes on stdout.
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
$path = $env:HOMECRAFT_INPUT
$out = [Console]::OpenStandardOutput()
if ($env:HOMECRAFT_MODE -eq 'project') {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($path)
    try {
        if ($archive.Entries.Count -gt 8192) { throw 'Too many files' }
        $plans = @($archive.Entries | Where-Object { $_.Name -match '\.plan$' })
        if (!$plans.Count -or $plans.Count -gt 256) { throw 'Invalid plan count' }
        $ix = -2 - [int]$env:HOMECRAFT_PAGE
        if ($ix -eq -1) {
            $rows = foreach ($p in $plans) {
                @{name=$p.FullName.Substring(0,[Math]::Min(512,$p.FullName.Length));size=$p.Length}
            }
            $bytes = [Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -Compress -InputObject @($rows)))
            $out.Write($bytes,0,$bytes.Length)
        } else {
            if ($ix -lt 0 -or $ix -ge $plans.Count) { throw 'Missing plan' }
            $p = $plans[$ix]
            if ($p.Length -gt 64MB -or $p.Length -lt 16) { throw 'Invalid plan size' }
            $stream = $p.Open()
            try {
                $buffer = New-Object byte[] 65536
                $remaining = $p.Length
                while ($remaining -gt 0) {
                    $n = $stream.Read($buffer,0,[int][Math]::Min($remaining,[long]$buffer.Length))
                    if (!$n) { throw 'Truncated plan' }
                    $out.Write($buffer,0,$n)
                    $remaining -= $n
                }
                if ($stream.ReadByte() -ne -1) { throw 'Invalid length' }
            } finally { $stream.Dispose() }
        }
    } finally { $archive.Dispose() }
    exit
}
if ($env:HOMECRAFT_MODE -eq 'workspace') {
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $archive = [IO.Compression.ZipFile]::OpenRead($path)
    try {
        if ($archive.Entries.Count -gt 512) { throw 'Too many entries' }
        $remaining = 4194304
        $files = foreach ($item in $archive.Entries) {
            if (!$item.Name) { continue }
            $text = ''
            if ($item.Name -match '\.(json|xml|csv|txt|tsv|hotkeys|toolbar|toolbars|macros)$' -and
                $item.Length -gt 0 -and $item.Length -le [Math]::Min($remaining,2097152)) {
                $remaining -= [int]$item.Length
                $stream = $item.Open()
                try {
                    $buffer = New-Object byte[] ([int]$item.Length)
                    $read = 0
                    while ($read -lt $buffer.Length) {
                        $n = $stream.Read($buffer,$read,$buffer.Length-$read)
                        if (!$n) { throw 'Incomplete entry' }
                        $read += $n
                    }
                    if ($stream.ReadByte() -ne -1) { throw 'Invalid entry length' }
                    $reader = [IO.StreamReader]::new([IO.MemoryStream]::new($buffer),[Text.UTF8Encoding]::new($false,$true),$true)
                    try { $text = $reader.ReadToEnd() } catch { $text = '' } finally { $reader.Dispose() }
                } finally { $stream.Dispose() }
            }
            if ($text.Contains([char]0)) { $text = '' }
            @{name=$item.Name.Substring(0,[Math]::Min(192,$item.Name.Length));text=$text}
        }
        $bytes=[Text.Encoding]::UTF8.GetBytes((ConvertTo-Json -Compress -InputObject @($files)))
        $out.Write($bytes,0,$bytes.Length)
    } finally { $archive.Dispose() }
    exit
}

Add-Type -AssemblyName PresentationCore
Add-Type -AssemblyName WindowsBase
if ([IO.Path]::GetExtension($path) -ieq '.pdf') {
    Add-Type -AssemblyName System.Runtime.WindowsRuntime
    $null=[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
    $null=[Windows.Data.Pdf.PdfDocument,Windows.Data.Pdf,ContentType=WindowsRuntime]
    $null=[Windows.Data.Pdf.PdfPageRenderOptions,Windows.Data.Pdf,ContentType=WindowsRuntime]
    $null=[Windows.Storage.Streams.InMemoryRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
    $methods=[System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object { $_.Name -eq 'AsTask' -and $_.GetParameters().Count -eq 1 }
    function Read-WinRtResult($operation, [Type]$type) {
        $m=$methods | Where-Object { $_.IsGenericMethod -and $_.GetParameters()[0].ParameterType.Name -like 'IAsyncOperation?1' } | Select-Object -First 1
        $m.MakeGenericMethod($type).Invoke($null,@($operation)).GetAwaiter().GetResult()
    }
    $file=Read-WinRtResult ([Windows.Storage.StorageFile]::GetFileFromPathAsync($path)) ([Windows.Storage.StorageFile])
    $pdf=Read-WinRtResult ([Windows.Data.Pdf.PdfDocument]::LoadFromFileAsync($file)) ([Windows.Data.Pdf.PdfDocument])
    $page=$pdf.GetPage([uint32]([int]$env:HOMECRAFT_PAGE-1))
    $image=[Windows.Storage.Streams.InMemoryRandomAccessStream]::new()
    $settings=[Windows.Data.Pdf.PdfPageRenderOptions]::new()
    $ratio=2048/[Math]::Max($page.Size.Width,$page.Size.Height)
    $settings.DestinationWidth=[uint32]($page.Size.Width*$ratio)
    $settings.DestinationHeight=[uint32]($page.Size.Height*$ratio)
    $action=$page.RenderToStreamAsync($image,$settings)
    $wait=$methods | Where-Object { !$_.IsGenericMethod -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncAction' } | Select-Object -First 1
    $wait.Invoke($null,@($action)).GetAwaiter().GetResult() | Out-Null
    $page.Dispose()
    $image.Seek(0)
    $stream=[IO.WindowsRuntimeStreamExtensions]::AsStreamForRead($image)
} else {
    $stream=[IO.File]::OpenRead($path)
}
try {
    $decoder=[Windows.Media.Imaging.BitmapDecoder]::Create($stream,[Windows.Media.Imaging.BitmapCreateOptions]::IgnoreColorProfile,[Windows.Media.Imaging.BitmapCacheOption]::None)
    $frame=$decoder.Frames[0]
    $w=$frame.PixelWidth
    $h=$frame.PixelHeight
    if ($w -lt 32 -or $h -lt 32 -or [long]$w*$h -gt 64000000) { throw 'Image size' }
    $s=[Math]::Min(1.0,2048.0/[Math]::Max($w,$h))
    $w=[int]($w*$s)
    $h=[int]($h*$s)
    $box=[Windows.Rect]::new(0,0,$w,$h)
    $drawing=[Windows.Media.DrawingVisual]::new()
    $ctx=$drawing.RenderOpen()
    $ctx.DrawRectangle([Windows.Media.Brushes]::White,$null,$box)
    $ctx.DrawImage($frame,$box)
    $ctx.Close()
    $bitmap=[Windows.Media.Imaging.RenderTargetBitmap]::new($w,$h,96,96,[Windows.Media.PixelFormats]::Pbgra32)
    $bitmap.Render($drawing)
    $gray=[Windows.Media.Imaging.FormatConvertedBitmap]::new($bitmap,[Windows.Media.PixelFormats]::Gray8,$null,0)
    $bytes=New-Object byte[] ($w*$h+8)
    [BitConverter]::GetBytes($w).CopyTo($bytes,0)
    [BitConverter]::GetBytes($h).CopyTo($bytes,4)
    $gray.CopyPixels([Windows.Int32Rect]::Empty,$bytes,$w,8)
    $out.Write($bytes,0,$bytes.Length)
} finally { $stream.Dispose() }
