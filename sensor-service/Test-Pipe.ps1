# Test the compatibility GET protocol with a normal Windows user account.
$ErrorActionPreference='Stop'
$pipe=[System.IO.Pipes.NamedPipeClientStream]::new('.', 'EmojiPad.Sensors.v1', [System.IO.Pipes.PipeDirection]::InOut)
try {
    $pipe.Connect(5000)
    $writer=[IO.StreamWriter]::new($pipe,[Text.UTF8Encoding]::new($false),1024,$true)
    $writer.AutoFlush=$true
    $reader=[IO.StreamReader]::new($pipe,[Text.Encoding]::UTF8,$false,1024,$true)
    $writer.WriteLine('GET')
    $result=$reader.ReadLineAsync()
    if (-not $result.Wait(8000)) {throw 'Pipe response timed out.'}
    $data=$result.Result | ConvertFrom-Json
    $data.sensors | Format-Table id,type,name,value,hwName -AutoSize
} finally { $pipe.Dispose() }
