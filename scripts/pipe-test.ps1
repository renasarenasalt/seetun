# Sends one request line to seetun-live and prints the answer.
# Example: powershell -File scripts\pipe-test.ps1 '{"type":"status"}'
param([Parameter(Mandatory = $true)][string]$Json)
$pipe = New-Object System.IO.Pipes.NamedPipeClientStream('.', 'seetun-live', [System.IO.Pipes.PipeDirection]::InOut)
try {
    $pipe.Connect(3000)
    $writer = New-Object System.IO.StreamWriter($pipe, (New-Object System.Text.UTF8Encoding($false)))
    $reader = New-Object System.IO.StreamReader($pipe, [System.Text.Encoding]::UTF8)
    $writer.WriteLine($Json)
    $writer.Flush()
    $reader.ReadLine()
} finally {
    $pipe.Dispose()
}
