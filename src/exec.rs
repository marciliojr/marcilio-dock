//! Interpreta a linha Exec de um arquivo .desktop.
//!
//! Segue as regras de aspas da especificação Desktop Entry e remove os
//! códigos de campo (%u, %F...) e os marcadores do KDE (@@u, @@),
//! que só fazem sentido quando o lançador abre arquivos.

/// Divide a linha em programa + argumentos, pronta para Command.
pub fn parse_exec(exec: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut in_arg = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_arg {
                    args.push(std::mem::take(&mut current));
                    in_arg = false;
                }
            }
            '\'' => {
                in_arg = true;
                for q in chars.by_ref() {
                    if q == '\'' {
                        break;
                    }
                    current.push(q);
                }
            }
            '"' => {
                in_arg = true;
                while let Some(q) = chars.next() {
                    if q == '"' {
                        break;
                    }
                    if q == '\\' {
                        match chars.peek() {
                            // Dentro de aspas duplas a barra escapa ", $, \ e crase.
                            Some('"') | Some('\u{60}') | Some('$') | Some('\\') => {
                                current.push(chars.next().unwrap());
                            }
                            _ => current.push('\\'),
                        }
                    } else {
                        current.push(q);
                    }
                }
            }
            '\\' => {
                in_arg = true;
                match chars.next() {
                    Some(next) => current.push(next),
                    None => current.push('\\'),
                }
            }
            _ => {
                in_arg = true;
                current.push(c);
            }
        }
    }
    if in_arg {
        args.push(current);
    }
    args.into_iter().filter_map(|arg| clean_arg(&arg)).collect()
}

const FIELD_CODES: [char; 13] = [
    'f', 'F', 'u', 'U', 'd', 'D', 'n', 'N', 'i', 'c', 'k', 'v', 'm',
];

fn clean_arg(arg: &str) -> Option<String> {
    if arg == "@@u" || arg == "@@" {
        return None;
    }
    let chars: Vec<char> = arg.chars().collect();
    // Um argumento que é só um código de campo (%i também leva o --icon junto).
    if chars.len() == 2 && chars[0] == '%' && FIELD_CODES.contains(&chars[1]) {
        return None;
    }
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '%' && i + 1 < chars.len() {
            let next = chars[i + 1];
            if next == '%' {
                out.push('%');
                i += 2;
                continue;
            }
            if FIELD_CODES.contains(&next) {
                // Código colado em outro texto: só tira o código.
                i += 2;
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    if out.is_empty() && !arg.is_empty() {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::parse_exec;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn splits_plain_commands() {
        assert_eq!(parse_exec("dolphin"), v(&["dolphin"]));
        assert_eq!(
            parse_exec("kioclient exec trash:/"),
            v(&["kioclient", "exec", "trash:/"])
        );
        assert_eq!(parse_exec("   "), Vec::<String>::new());
        assert_eq!(parse_exec(""), Vec::<String>::new());
    }

    #[test]
    fn keeps_quoted_paths_with_spaces() {
        assert_eq!(
            parse_exec("\"/opt/My Apps/editor\" --new"),
            v(&["/opt/My Apps/editor", "--new"])
        );
        assert_eq!(
            parse_exec("'/home/user/My Apps/run.sh' 'dois argumentos'"),
            v(&["/home/user/My Apps/run.sh", "dois argumentos"])
        );
        assert_eq!(
            parse_exec("app \"aspas 'simples' dentro\""),
            v(&["app", "aspas 'simples' dentro"])
        );
    }

    #[test]
    fn handles_escaped_spaces_and_characters() {
        assert_eq!(
            parse_exec("/opt/My\\ Apps/editor --flag"),
            v(&["/opt/My Apps/editor", "--flag"])
        );
        assert_eq!(
            parse_exec("app \"diz \\\"oi\\\"\" barra\\\\fim"),
            v(&["app", "diz \"oi\"", "barra\\fim"])
        );
        assert_eq!(parse_exec("app fim\\"), v(&["app", "fim\\"]));
    }

    #[test]
    fn strips_field_codes_and_kde_markers() {
        assert_eq!(parse_exec("firefox %u"), v(&["firefox"]));
        assert_eq!(parse_exec("firefox %U"), v(&["firefox"]));
        assert_eq!(parse_exec("code %F"), v(&["code"]));
        assert_eq!(
            parse_exec("app %f %d %D %n %N %c %k %v %m"),
            v(&["app"])
        );
        assert_eq!(parse_exec("app --icon %i --go"), v(&["app", "--icon", "--go"]));
        assert_eq!(
            parse_exec(
                "/usr/bin/flatpak run --branch=stable --arch=x86_64 --command=/app/bin/chrome --file-forwarding com.google.Chrome @@u @@"
            ),
            v(&[
                "/usr/bin/flatpak",
                "run",
                "--branch=stable",
                "--arch=x86_64",
                "--command=/app/bin/chrome",
                "--file-forwarding",
                "com.google.Chrome"
            ])
        );
    }

    #[test]
    fn unescapes_percent_and_handles_attached_codes() {
        assert_eq!(parse_exec("app 100%%"), v(&["app", "100%"]));
        assert_eq!(parse_exec("app --url=%u"), v(&["app", "--url="]));
        assert_eq!(parse_exec("app %%u"), v(&["app", "%u"]));
        assert_eq!(parse_exec("app %z"), v(&["app", "%z"]));
    }

    #[test]
    fn keeps_empty_quoted_arguments() {
        assert_eq!(parse_exec("app \"\" fim"), v(&["app", "", "fim"]));
        assert_eq!(parse_exec("app \"sem fim"), v(&["app", "sem fim"]));
    }
}
