const SAFE_PROGRAMS: &[&str] = &[
    "awk", "bat", "cat", "cd", "cmp", "command", "cut", "date", "df", "diff", "du", "echo",
    "false", "file", "find", "grep", "head", "jq", "ls", "printf", "pwd", "rg", "rustup", "sed",
    "sort", "stat", "tail", "tree", "true", "uname", "uniq", "wc", "which", "whoami",
];

pub fn command_is_safe(command: &str) -> bool {
    let Some(segments) = split_segments(command.trim()) else {
        return false;
    };
    if segments.is_empty() {
        return false;
    }
    segments
        .iter()
        .all(|segment| single_command_is_safe(segment.trim()))
}

fn is_shell_var_start(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '_' | '(' | '{' | '@' | '*' | '#' | '?' | '-' | '!' | '$'
        )
}

/// Split on unquoted `|`, `;`, and `&&`. Returns `None` for unquoted shell
/// operators that can write, background, or substitute (`>`, `<`, `&`, `||`,
/// `(`, `)`, backticks, `$(`, `${`, `$VAR`), or for unbalanced quotes.
fn split_segments(command: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = command.chars().collect();
    let mut segments = vec![String::new()];
    let mut quote: Option<char> = None;
    let mut escape = false;
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if escape {
            segments.last_mut()?.push(c);
            escape = false;
            i += 1;
            continue;
        }
        if c == '\\' && quote != Some('\'') {
            escape = true;
            segments.last_mut()?.push(c);
            i += 1;
            continue;
        }
        if let Some(q) = quote {
            if q == '"' {
                if c == '`' {
                    return None;
                }
                if c == '$' && next.is_some_and(is_shell_var_start) {
                    return None;
                }
            }
            segments.last_mut()?.push(c);
            if c == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match c {
            '\'' | '"' => {
                quote = Some(c);
                segments.last_mut()?.push(c);
            }
            '$' if next.is_some_and(is_shell_var_start) => return None,
            '|' => {
                if next == Some('|') {
                    return None;
                }
                segments.push(String::new());
            }
            ';' => segments.push(String::new()),
            '&' => {
                if next == Some('&') {
                    segments.push(String::new());
                    i += 1;
                } else {
                    return None;
                }
            }
            '>' | '<' | '`' | '(' | ')' | '\n' | '\r' => return None,
            _ => segments.last_mut()?.push(c),
        }
        i += 1;
    }
    if escape || quote.is_some() {
        return None;
    }
    Some(segments)
}

fn tokenize_shell_segment(segment: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote: Option<char> = None;
    let mut escape = false;

    for ch in segment.chars() {
        if escape {
            if quote == Some('"') && !matches!(ch, '\\' | '"' | '$' | '`' | '\n') {
                current.push('\\');
            }
            current.push(ch);
            escape = false;
            in_token = true;
            continue;
        }
        if ch == '\\' && quote != Some('\'') {
            escape = true;
            in_token = true;
            continue;
        }
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                current.push(ch);
            }
            in_token = true;
            continue;
        }
        match ch {
            '\'' | '"' => {
                quote = Some(ch);
                in_token = true;
            }
            c if c.is_whitespace() => {
                if in_token {
                    tokens.push(std::mem::take(&mut current));
                    in_token = false;
                }
            }
            _ => {
                current.push(ch);
                in_token = true;
            }
        }
    }
    if escape || quote.is_some() {
        return None;
    }
    if in_token {
        tokens.push(current);
    }
    Some(tokens)
}

fn is_sensitive_arg(arg: &str) -> bool {
    let normalized = arg.replace('\\', "/").to_ascii_lowercase();
    let base = normalized.rsplit('/').next().unwrap_or(&normalized);
    if matches!(base, ".env.example" | ".env.sample" | ".env.template") {
        return false;
    }
    if base == ".env"
        || base.starts_with(".env.")
        || base.ends_with(".env")
        || base == ".envrc"
        || matches!(
            base.rsplit('.').next(),
            Some("pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "pk8" | "ppk" | "kdbx")
        )
        || matches!(
            base,
            "id_rsa"
                | "id_dsa"
                | "id_ecdsa"
                | "id_ed25519"
                | "id_ed25519_sk"
                | "id_ecdsa_sk"
                | ".netrc"
                | "_netrc"
                | ".npmrc"
                | ".pypirc"
                | "auth.json"
                | ".htpasswd"
                | ".pgpass"
                | ".my.cnf"
                | "meerai.db"
        )
        || base.starts_with("credentials")
        || normalized.contains("/.aws/credentials")
        || normalized.ends_with(".aws/credentials")
        || normalized.contains("/.aws/config")
        || normalized.ends_with(".aws/config")
        || normalized.contains("/.docker/config.json")
        || normalized.ends_with(".docker/config.json")
        || normalized.contains("/.kube/config")
        || normalized.ends_with(".kube/config")
        || normalized.contains("/.gnupg")
        || normalized.ends_with(".gnupg")
        || normalized.ends_with(".git-credentials")
    {
        return true;
    }
    if (base.contains("secret") || base.contains("credential"))
        && matches!(
            base.rsplit('.').next(),
            Some("json" | "yml" | "yaml" | "toml" | "txt")
        )
    {
        return true;
    }
    false
}

fn has_unsafe_path_arg(args: &[String]) -> bool {
    args.iter().any(|arg| {
        arg.starts_with('/')
            || arg.starts_with('~')
            || arg == ".."
            || arg.starts_with("../")
            || arg.starts_with("..\\")
            || arg.contains("/../")
            || arg.contains("\\..\\")
            || arg.ends_with("/..")
            || arg.contains(":\\")
            || is_sensitive_arg(arg)
    })
}

fn has_short_flag(arg: &str, flag: char) -> bool {
    arg.starts_with('-') && !arg.starts_with("--") && arg[1..].contains(flag)
}

fn single_command_is_safe(trimmed: &str) -> bool {
    if trimmed.is_empty() {
        return false;
    }
    let Some(tokens) = tokenize_shell_segment(trimmed) else {
        return false;
    };
    let Some((program_token, raw_args)) = tokens.split_first() else {
        return false;
    };
    if program_token.contains('=') {
        return false;
    }
    let program = program_token
        .rsplit('/')
        .next()
        .unwrap_or(program_token.as_str());
    if has_unsafe_path_arg(raw_args) {
        return false;
    }
    let args: Vec<&str> = raw_args.iter().map(String::as_str).collect();

    if program == "git" {
        return git_is_safe(&args);
    }
    if !SAFE_PROGRAMS.contains(&program) {
        return false;
    }
    match program {
        "find" => !args.iter().any(|arg| {
            matches!(
                *arg,
                "-exec" | "-execdir" | "-ok" | "-okdir" | "-delete" | "-fls"
            ) || arg.starts_with("-fprint")
        }),
        "sort" => !args.iter().any(|arg| {
            has_short_flag(arg, 'o')
                || has_short_flag(arg, 'T')
                || arg.starts_with("--output")
                || arg.starts_with("--compress-program")
                || arg.starts_with("--files0-from")
                || arg.starts_with("--temporary-directory")
        }),
        "tree" => !args
            .iter()
            .any(|arg| has_short_flag(arg, 'o') || arg.starts_with("--output")),
        "bat" => !args
            .iter()
            .any(|arg| arg.starts_with("--pager") || arg.starts_with("--lessopen")),
        "rg" | "grep" => !args.iter().any(|arg| {
            arg.starts_with("--pre")
                || arg.starts_with("--hostname-bin")
                || arg.starts_with("--file")
                || has_short_flag(arg, 'f')
        }),
        "date" => !args.iter().any(|arg| {
            has_short_flag(arg, 's')
                || has_short_flag(arg, 'f')
                || arg.starts_with("--set")
                || arg.starts_with("--file")
        }),
        "sed" => sed_is_safe(&args),
        "awk" => awk_is_safe(&args),
        "rustup" => rustup_is_safe(&args),
        "command" => command_is_probe(&args),
        _ => true,
    }
}

fn rustup_is_safe(args: &[&str]) -> bool {
    match args {
        ["--version"] | ["-V"] | ["show"] => true,
        ["toolchain", "list", rest @ ..] => rest.iter().all(|arg| !arg.starts_with('-')),
        ["toolchain", "show", rest @ ..] => rest.iter().all(|arg| !arg.starts_with('-')),
        ["target", "list", "--installed"] | ["target", "list"] => true,
        _ => false,
    }
}

fn command_is_probe(args: &[&str]) -> bool {
    let Some((flag, programs)) = args.split_first() else {
        return false;
    };
    flag == &"-v" && !programs.is_empty() && programs.iter().all(|arg| !arg.starts_with('-'))
}

fn sed_is_safe(args: &[&str]) -> bool {
    let mut scripts: Vec<&str> = Vec::new();
    let mut positional_count = 0usize;
    let mut iter = args.iter();
    while let Some(&arg) = iter.next() {
        if arg == "--" {
            if scripts.is_empty()
                && let Some(&script) = iter.next()
            {
                scripts.push(script);
            }
            break;
        }
        if let Some(expr) = arg.strip_prefix("--expression=") {
            scripts.push(expr);
            continue;
        }
        if arg == "--expression" {
            let Some(&expr) = iter.next() else {
                return false;
            };
            scripts.push(expr);
            continue;
        }
        if matches!(arg, "--quiet" | "--silent" | "--regexp-extended") {
            continue;
        }
        if arg == "-e" {
            let Some(&expr) = iter.next() else {
                return false;
            };
            scripts.push(expr);
            continue;
        }
        if let Some(expr) = arg.strip_prefix("-e") {
            scripts.push(expr);
            continue;
        }
        if let Some(flags) = arg.strip_prefix('-') {
            if flags.starts_with('-') || flags.is_empty() {
                return false;
            }
            if !flags.chars().all(|ch| matches!(ch, 'n' | 'E' | 'r')) {
                return false;
            }
            continue;
        }
        if positional_count == 0 && scripts.is_empty() {
            scripts.push(arg);
        }
        positional_count += 1;
    }
    if scripts.is_empty() {
        return false;
    }
    scripts.into_iter().all(sed_script_is_safe)
}

fn sed_script_is_safe(script: &str) -> bool {
    for part in script.split([';', '\n']) {
        let cmd = part.trim();
        if cmd.is_empty() {
            continue;
        }
        if !(is_safe_sed_print(cmd) || is_safe_sed_sub(cmd)) {
            return false;
        }
    }
    true
}

fn is_sed_addr(addr: &str) -> bool {
    !addr.is_empty() && (addr == "$" || addr.bytes().all(|b| b.is_ascii_digit()))
}

fn is_safe_sed_print(cmd: &str) -> bool {
    let Some(body) = cmd.strip_suffix('p') else {
        return false;
    };
    let body = body.trim();
    if body.is_empty() {
        return true;
    }
    match body.split_once(',') {
        Some((start, end)) => is_sed_addr(start.trim()) && is_sed_addr(end.trim()),
        None => is_sed_addr(body),
    }
}

fn is_safe_sed_sub(cmd: &str) -> bool {
    let mut chars = cmd.chars();
    if chars.next() != Some('s') {
        return false;
    }
    let Some(delim) = chars.next() else {
        return false;
    };
    if delim.is_whitespace() || delim == '\\' {
        return false;
    }
    let mut fields = 0usize;
    let mut escaped = false;
    let mut rest = "";
    let iter = chars.as_str().char_indices();
    for (idx, ch) in iter {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == delim {
            fields += 1;
            if fields == 2 {
                rest = &chars.as_str()[idx + ch.len_utf8()..];
                break;
            }
        }
    }
    if fields != 2 || escaped {
        return false;
    }
    rest.chars()
        .all(|ch| matches!(ch, 'g' | 'p' | 'i' | 'I') || ch.is_ascii_digit())
}

fn awk_is_safe(args: &[&str]) -> bool {
    if args.is_empty() || args.iter().any(|arg| arg.starts_with('-')) {
        return false;
    }
    let script = args[0];
    script.split("&&").map(str::trim).all(nr_condition)
}

fn nr_condition(condition: &str) -> bool {
    let Some(rest) = condition.trim().strip_prefix("NR") else {
        return false;
    };
    let rest = rest.trim_start();
    let rest = if let Some(rest) = rest.strip_prefix(">=") {
        rest
    } else if let Some(rest) = rest.strip_prefix("<=") {
        rest
    } else if let Some(rest) = rest.strip_prefix("==") {
        rest
    } else if let Some(rest) = rest.strip_prefix("!=") {
        rest
    } else if let Some(rest) = rest.strip_prefix('>') {
        rest
    } else if let Some(rest) = rest.strip_prefix('<') {
        rest
    } else {
        return false;
    };
    rest.trim().parse::<u64>().is_ok()
}

fn git_is_safe(args: &[&str]) -> bool {
    let Some(subcommand) = args.first().copied() else {
        return false;
    };
    let rest = &args[1..];
    if rest.iter().any(|arg| {
        *arg == "-O"
            || arg.starts_with("-O")
            || arg.starts_with("--open-files-in-pager")
            || arg.starts_with("--output")
            || *arg == "--ext-diff"
            || *arg == "--textconv"
            || arg.starts_with("--exec")
            || *arg == "-c"
            || arg.starts_with("--config")
    }) {
        return false;
    }
    match subcommand {
        "status" | "diff" | "log" | "show" | "blame" | "describe" | "rev-parse" | "ls-files"
        | "shortlog" | "grep" | "rev-list" | "cat-file" => true,
        "hash-object" => !rest
            .iter()
            .any(|arg| *arg == "-w" || *arg == "--write" || *arg == "--stdin-paths"),
        "branch" => {
            let mut has_list_flag = false;
            for arg in rest {
                if matches!(
                    *arg,
                    "-l" | "--list"
                        | "-a"
                        | "--all"
                        | "-r"
                        | "--remotes"
                        | "-v"
                        | "-vv"
                        | "--verbose"
                        | "--show-current"
                        | "--no-color"
                        | "--color"
                ) {
                    if matches!(*arg, "-l" | "--list") {
                        has_list_flag = true;
                    }
                    continue;
                }
                if arg.starts_with('-') || !has_list_flag {
                    return false;
                }
            }
            true
        }
        "remote" => rest.iter().all(|arg| matches!(*arg, "-v" | "--verbose")),
        "stash" => rest == ["list"],
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::command_is_safe;

    #[test]
    fn allows_read_only_inspection() {
        for command in [
            "ls -la",
            "cat src/main.rs",
            "rg TODO src",
            "grep -rn retry .",
            "git status",
            "git diff HEAD~1",
            "git log --oneline -5",
            "git branch --list",
            "git stash list",
            "find . -name '*.rs'",
            "wc -l src/lib.rs",
            "sort Cargo.toml",
            "date",
            "git status && git diff",
            "cd src && ls",
            "rg retry src | head -20",
            "git log --oneline -5; git status",
            "sed -n '1,20p' src/main.rs",
            "sed 's/a/b/' file.txt",
            "grep -n \"render_active_modal\\|Revert\\|click for actions\" meerai-tui/src/ui.rs | head -30; sed -n '95,140p' meerai-tui/src/ui.rs",
            "grep -n 'a|b' src | head -5",
            "awk 'NR>=714 && NR<=1190' meerai-tui/src/ui.rs | grep -n \"width\"",
            "awk 'NR>=700 && NR<=760' meerai-tui/src/ui.rs",
            "grep -rn \"Revert\\b\" meerai-tui/src/ui.rs | head",
            "grep -n \"Message \\\"\\|centered_rect_fixed\" meerai-tui/src/ui.rs | head",
        ] {
            assert!(command_is_safe(command), "expected safe: {command}");
        }
    }

    #[test]
    fn matches_the_observed_session_commands() {
        for command in [
            "pwd; git status --short; command -v cargo rustup node python3; ls scripts; uname -a",
            "rustup toolchain list; git diff --stat HEAD; command -v wasm-bindgen; ls scripts",
            "git status --short; git diff --check",
            "git status --short; git log --oneline -3",
            "git status --short; ls -a | grep -E 'playwright|package' ",
            "git status --short; rustup toolchain list; ls scripts; ls -a | grep -E 'playwright|package' ",
            "git status --short; ls; ls meerai-web-client; rg -n 'search|Search|modal' meerai-web-client/src/views/modals.rs; rg -n 'Search|search' meerai-web-client/src/{keymap.rs,transport/wasm.rs}",
            "cat AGENTS.md; find meerai-web-client -name AGENTS.md; sed -n '1,168p' meerai-web-client/src/views/modals.rs",
            "sed -n '1,70p' meerai-web-client/src/transport.rs; cat meerai-web-client/Cargo.toml; rustup target list --installed",
            "git status --short; git diff --stat",
            "git status --short; cat AGENTS.md; grep -RnE 'SessionSelect|session_select' meerai-web-client/src",
            "grep -rn 'Sessions' docs/browser-ui.md README.md | head -30",
            "grep -n 'modal' docs/browser-ui.md | head -40",
            "grep -rn 'web' .agents/repo/profile.md | sed -n '1,20p'",
            "grep -n 'sessions' meerai-web-client/src/state.rs | sed -n '1,10p'; echo ---; sed -n '1840,1870p' meerai-web-client/src/state.rs",
        ] {
            assert!(command_is_safe(command), "expected safe: {command}");
        }
        for command in [
            "rustup toolchain list; rustup target list --installed; command -v wasm-bindgen; ls /Applications",
            "git status --short; ls -a; ls meerai-web-client; grep -inE 'search|modal' meerai-web-client/src/views/modals.rs; grep -in search meerai-web-client/src/{keymap.rs,transport/wasm.rs} || true",
            "grep -n 'leptos_dom\\|set_timeout' ~/.cargo/registry/src/*/leptos-0.8.*/src/lib.rs; uname -a",
            "cargo check -p meerai-web-client --target wasm32-unknown-unknown --message-format short; git status --short",
            "cargo fmt --all && cargo clippy -p meerai-web-client --all-targets && cargo test -p meerai-web-client --quiet",
            "mkdir -p meerai-web-client/src/state; python3 - <<'PY'\nfrom pathlib import Path\nPY\ncat > meerai-web-client/src/views/sessions.rs <<'EOF'\nEOF",
            "cat >> meerai-web-client/styles/app.css <<'EOF'\n.x { y: z; }\nEOF\ncargo fmt --all",
            "cargo check -p meerai-web-client --all-targets 2>&1 | tail -40",
            "cargo test -p meerai-web-client 2>&1 | tail -20",
            "cargo fmt --all -- --check 2>&1 | head -30; echo '---'; cargo test -p meerai-web-client 2>&1 | tail -8",
            "cd meerai-web-client && sed -n '3674,3675p' styles/app.css && sed -i '' '3523,3674d' styles/app.css && wc -l styles/app.css",
            "grep -n 'leptos_dom' ~/.cargo/registry/src/*/leptos-0.8.*/src/lib.rs; uname -a",
            "cat /etc/passwd",
            "grep -rn 'retry' /srv/workspace",
            "command -v",
            "command -v cargo -x",
            "command rm -rf target",
            "rustup run stable cargo test",
            "rustup target add wasm32-unknown-unknown",
            "rustup toolchain install nightly",
            "rustup target list --toolchain nightly",
            "git hash-object -w file.txt",
            "git commit -m x",
            "python3 -c 'print(1)'",
            "cargo test",
            "ls && rm -rf target",
            "cat a > b",
            "ls &",
        ] {
            assert!(!command_is_safe(command), "expected unsafe: {command}");
        }
    }

    #[test]
    fn rejects_mutating_or_composed_commands() {
        for command in [
            "rm -rf target",
            "git commit -m x",
            "git branch -D old",
            "git remote add origin x",
            "git stash pop",
            "sort -o out.txt in.txt",
            "find . -delete",
            "find . -exec rm {} ;",
            "cat a > b",
            "ls | sh",
            "echo hi && rm -rf x",
            "FOO=1 ls",
            "python3 -c 'print(1)'",
            "cat /etc/passwd",
            "cat ../../secret.txt",
            "cat ~/.ssh/id_rsa",
            "git status || true",
            "ls && rm -rf target",
            "cat a | sh",
            "ls; cargo test",
            "ls &",
            "cargo test",
            "date -s '2020-01-01'",
            "awk '{system(\"rm -rf x\")}' f",
            "awk 'BEGIN{print > \"out\"}'",
            "awk -f script.awk data.txt",
            "awk '{print $1}' data.txt",
            "awk -v x='NR==1' 'BEGIN{system(\"id\")}' data.txt",
            "awk -e 'NR==1' -e 'BEGIN{system(\"id\")}' data.txt",
            "awk -i inplace 'NR==1' data.txt",
            "echo \"`rm -rf src`\"",
            "cat $HOME/.ssh/id_rsa",
            "cat \"$HOME/.ssh/id_rsa\"",
            "cat '/etc/passwd'",
            "cat '../secret.txt'",
            "cat \"~/.ssh/id_rsa\"",
            "cat .env",
            "cat .ENV",
            "cat id_rsa",
            "cat credentials.json",
            "sed -ni '1p' file.txt",
            "sed -fscript.sed file.txt",
            "sed -e'1w out' file.txt",
            "sed '1e id' file.txt",
            "sed 's|a|b|e' file.txt",
            "sed 's#a#b#w out' file.txt",
            "rg --pre=sh pattern src",
            "git grep -O sh pattern",
            "git diff --output=out.txt",
            "git branch -f main HEAD~1",
            "git hash-object --write file.txt",
            "find . -fls out.txt",
            "sort --output=out.txt in.txt",
            "tree -o out.txt",
            "",
        ] {
            assert!(!command_is_safe(command), "expected unsafe: {command}");
        }
        assert!(command_is_safe("grep -n \"foo$\" src/main.rs"));
        assert!(command_is_safe("cat .env.example"));
    }
}
