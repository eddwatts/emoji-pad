# Run in a normal user PowerShell against the installed Stage 11A service.
# Close Studio's System monitor during the test (the compatibility pipe has
# one client at a time). No service changes, COM access, or host actions.
$ErrorActionPreference='Stop'
function Open-Pipe {
    $p=[System.IO.Pipes.NamedPipeClientStream]::new('.', 'EmojiPad.Sensors.v1', [System.IO.Pipes.PipeDirection]::InOut, [System.IO.Pipes.PipeOptions]::Asynchronous)
    try { $p.Connect(5000); return $p } catch { $p.Dispose(); throw }
}
function Write-Request($p,[string]$txt) {
    $buf=[Text.Encoding]::UTF8.GetBytes($txt)
    $p.Write($buf,0,$buf.Length); $p.Flush()
}
function Test-Get([switch]$Split) {
    $p=Open-Pipe
    try {
        if($Split){Write-Request $p 'G'; Start-Sleep -Milliseconds 50; Write-Request $p "ET`n"}
        else{Write-Request $p "GET`n"}
        $r=[IO.StreamReader]::new($p,[Text.Encoding]::UTF8,$false,1024,$true)
        try {
            $t=$r.ReadLineAsync()
            if(-not $t.Wait(8000)){throw 'GET timed out'}
            if([string]::IsNullOrWhiteSpace($t.Result)){throw 'GET returned no response'}
            $data=$t.Result | ConvertFrom-Json
            if('sensors' -notin @($data.PSObject.Properties.Name)){throw 'Missing sensors JSON envelope'}
        } finally {$r.Dispose()}
    } finally {$p.Dispose()}
}
function Test-Rejected([string]$request) {
    $p=Open-Pipe
    try {
        if($request){Write-Request $p $request}
        $buf=New-Object byte[] 16
        $t=$p.ReadAsync($buf,0,$buf.Length)
        $closed=$false
        try {
            if(-not $t.Wait(12000)){throw 'Pipe did not close rejected or idle client'}
        } catch [System.AggregateException] {
            if($t.Exception.GetBaseException() -is [System.IO.IOException]){$closed=$true}else{throw}
        }
        if(-not $closed -and $t.Result -ne 0){throw 'Rejected client received unexpected data'}
    } finally {$p.Dispose()}
}
Test-Get
Test-Get -Split
Test-Rejected "INVALID`n"
Test-Get
Write-Host 'Testing idle client expiry (about 8 seconds)...'
Test-Rejected ''
1..5 | ForEach-Object {Test-Get}
Write-Host 'PASS: valid GET, split request, rejection, idle client expiry and reconnect.' -ForegroundColor Green
