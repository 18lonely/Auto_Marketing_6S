# Synthetic label for the local mixed-load measurement. Run under Windows PowerShell 5.1.
param([int]$Iterations=20)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing,System.Runtime.WindowsRuntime
$null=[Windows.Media.Ocr.OcrEngine,Windows.Foundation,ContentType=WindowsRuntime]
$null=[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime]
$null=[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null=[Windows.Graphics.Imaging.SoftwareBitmap,Windows.Graphics.Imaging,ContentType=WindowsRuntime]
$null=[Windows.Storage.Streams.IRandomAccessStream,Windows.Storage.Streams,ContentType=WindowsRuntime]
$asTask=[System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {
    $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and
    $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1'
} | Select-Object -First 1
function Await-Operation($operation,[Type]$type) {
    $task=$asTask.MakeGenericMethod($type).Invoke($null,@($operation))
    $task.GetAwaiter().GetResult()
}
$label=Join-Path ([IO.Path]::GetTempPath()) ("am-label-"+[guid]::NewGuid()+".png")
$image=New-Object Drawing.Bitmap 640,100
$graphics=[Drawing.Graphics]::FromImage($image)
$font=New-Object Drawing.Font 'Arial',36
try {
    $graphics.Clear([Drawing.Color]::White)
    $graphics.DrawString('TRA SEN SP-12',$font,[Drawing.Brushes]::Black,10,10)
    $image.Save($label,[Drawing.Imaging.ImageFormat]::Png)
} finally {$font.Dispose();$graphics.Dispose();$image.Dispose()}
try {
    $engine=[Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
    if(!$engine){throw 'No Windows OCR language installed'}
    $file=Await-Operation ([Windows.Storage.StorageFile]::GetFileFromPathAsync($label)) ([Windows.Storage.StorageFile])
    $stream=Await-Operation ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
    $decoder=Await-Operation ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
    $bitmap=Await-Operation ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
    $watch=[Diagnostics.Stopwatch]::StartNew()
    for($i=0;$i -lt $Iterations;$i++){
        $result=Await-Operation ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult,Windows.Foundation,ContentType=WindowsRuntime])
        if($result.Text -notmatch 'SP\s*-\s*12'){throw "Unexpected OCR result $($result.Text)"}
    }
    [pscustomobject]@{iterations=$Iterations;elapsedMs=$watch.ElapsedMilliseconds;text=$result.Text} | ConvertTo-Json -Compress
} finally {
    if($bitmap){$bitmap.Dispose()}
    if($stream){$stream.Dispose()}
    Remove-Item -LiteralPath $label
}
