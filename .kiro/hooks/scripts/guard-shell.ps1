# PreToolUse guard for execute_pwsh: asks the user before risky commands run.
# Reads the hook payload (JSON) from stdin and searches it as raw text, so it
# does not depend on the exact payload shape.
$raw = [Console]::In.ReadToEnd()

$rules = @(
    @{ re = 'wrangler\s+(deploy|publish)';                 why = 'Deploys the Cloudflare worker' }
    @{ re = 'wrangler\s+secret\s+(delete|put)';            why = 'Changes Cloudflare worker secrets' }
    @{ re = 'git\s+push\b.*(--force|\s-f\b|--force-with-lease)'; why = 'Force-pushes git history' }
    @{ re = 'git\s+reset\s+--hard';                         why = 'Discards uncommitted changes' }
    @{ re = 'git\s+clean\s+-[a-z]*f';                       why = 'Deletes untracked files' }
    @{ re = 'git\s+(checkout|restore)\s+(--\s+)?\.';        why = 'Discards working-tree changes' }
    @{ re = 'Remove-Item\b.*-Recurse|\brm\s+-[a-z]*r[a-z]*f|\brmdir\s+/s'; why = 'Recursive delete' }
    @{ re = 'supabase\s+db\s+(reset|push)';                 why = 'Changes the Supabase database' }
    @{ re = '\b(DROP\s+(TABLE|SCHEMA|DATABASE)|TRUNCATE\s+TABLE?)\b'; why = 'Destructive SQL' }
)

foreach ($r in $rules) {
    if ($raw -match "(?i)$($r.re)") {
        $out = @{
            hookSpecificOutput = @{
                permissionDecision       = 'ask'
                permissionDecisionReason = "guard-shell: $($r.why). Confirm before running."
            }
        }
        $out | ConvertTo-Json -Compress -Depth 5
        exit 0
    }
}
exit 0
