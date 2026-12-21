use std::io::{self, BufRead, IsTerminal, Write};

use super::{ReleaseWindowError, SecretValue};

/// Asks the person running the release for values: on the terminal, or one
/// line each from standard input when that is not a terminal (for example a
/// pipe from a password manager).
pub struct Prompter<R> {
    input: R,
    terminal: bool,
}

impl Prompter<io::StdinLock<'static>> {
    pub fn stdin() -> Self {
        let stdin = io::stdin();
        Self::new(stdin.lock(), stdin.is_terminal())
    }
}

impl<R: BufRead> Prompter<R> {
    /// Reads from `input`; `terminal` says whether a person types there, so
    /// prompts are shown and hidden values are read without echo.
    pub fn new(input: R, terminal: bool) -> Self {
        Self { input, terminal }
    }

    /// One answer that may be shown, trimmed; it may be empty.
    pub fn line(&mut self, prompt: &str) -> Result<String, ReleaseWindowError> {
        if self.terminal {
            eprint!("{prompt}");
            io::stderr()
                .flush()
                .map_err(ReleaseWindowError::ReadInput)?;
        }
        let mut line = String::new();
        let read = self
            .input
            .read_line(&mut line)
            .map_err(ReleaseWindowError::ReadInput)?;
        if read == 0 {
            return Err(ReleaseWindowError::EndOfInput {
                prompt: prompt.trim().to_string(),
            });
        }
        Ok(line.trim().to_string())
    }

    /// One secret value, read without echo on the terminal; it may not be
    /// empty.
    pub fn hidden(&mut self, prompt: &str) -> Result<SecretValue, ReleaseWindowError> {
        if self.terminal {
            let value =
                rpassword::prompt_password(prompt).map_err(ReleaseWindowError::ReadSecret)?;
            return SecretValue::new(value);
        }
        let mut line = String::new();
        self.input
            .read_line(&mut line)
            .map_err(ReleaseWindowError::ReadSecret)?;
        SecretValue::new(line)
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn reads_one_line_per_answer_from_a_pipe() {
        let mut prompter = Prompter::new(Cursor::new("4.0.6\n  bot-user \ndckr_pat_x\n"), false);
        assert_eq!(prompter.line("version: ").unwrap(), "4.0.6");
        assert_eq!(prompter.line("user: ").unwrap(), "bot-user");
        assert_eq!(prompter.hidden("token: ").unwrap().expose(), "dckr_pat_x");
    }

    #[test]
    fn an_empty_line_is_an_empty_answer_but_not_a_secret() {
        let mut prompter = Prompter::new(Cursor::new("\n\n"), false);
        assert_eq!(prompter.line("version: ").unwrap(), "");
        assert!(matches!(
            prompter.hidden("token: "),
            Err(ReleaseWindowError::EmptySecret)
        ));
    }

    #[test]
    fn running_out_of_input_is_an_error() {
        let mut prompter = Prompter::new(Cursor::new(""), false);
        assert!(matches!(
            prompter.line("Docker Hub user: "),
            Err(ReleaseWindowError::EndOfInput { .. })
        ));
    }
}
