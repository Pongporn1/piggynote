# PreToolUse guard for file-edit tools: asks the user before an existing
# Supabase SQL file is modified. Those files may already have been applied to
# the database, so changes should normally go into a new numbered migration.
$raw = [Console]::In.ReadToEnd()
$root = 'k:\Projects\piggynote'

# Match paths like supabase/004_more.sql or supabase\\schema.sql (JSON-escaped).
$found = [regex]::Matches($raw, '(?i)supabase(?:\\\\|\\|/)+([A-Za-z0-9_\-]+\.sql)')
foreach ($m in $found) {
    $file = Join-Path $root (Join-Path 'supabase' $m.Groups[1].Value)
    if (Test-Path -LiteralPath $file) {
        $out = @{
            hookSpecificOutput = @{
                permissionDecision       = 'ask'
                permissionDecisionReason = "guard-migrations: supabase/$($m.Groups[1].Value) already exists and may already be applied. Prefer a new numbered migration file."
            }
        }
        $out | ConvertTo-Json -Compress -Depth 5
        exit 0
    }
}
exit 0
