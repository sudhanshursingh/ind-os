//! Ind OS Userspace Shell Library (`indus-shell`)
//!
//! Standards:
//! - REQ-USE-201, REQ-USE-202, REQ-USE-203
//! - INV-SH-001: Bounded panic-free parsing
//! - INV-SH-002: Pipelines as capability-mediated IPC chains

#![no_std]

pub mod commands;
pub mod parser;
pub mod pipeline;
pub mod types;

pub use commands::{BuiltinCommands, CommandContext};
pub use parser::ShellParser;
pub use pipeline::PipelineEngine;
pub use types::{CommandInvocation, ParseError, ShellError, MAX_ARGS, MAX_OUTPUT_BUFFER, MAX_PIPELINE_STAGES};

pub struct ShellSession;

impl ShellSession {
    pub fn execute_line<'a>(line: &'a str, output: &mut [u8]) -> Result<usize, ShellError> {
        let mut stages = [
            CommandInvocation::empty(),
            CommandInvocation::empty(),
            CommandInvocation::empty(),
            CommandInvocation::empty(),
        ];
        let count = ShellParser::parse_pipeline(line, &mut stages)
            .map_err(|_| ShellError::PipelineError)?;

        PipelineEngine::execute_pipeline(&stages, count, output)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_inv_sh_001_002_parse_pipeline_and_builtins() {
        let mut out = [0u8; 512];
        let n = ShellSession::execute_line("echo \"indos dogfood\" | cat", &mut out).unwrap();
        assert_eq!(core::str::from_utf8(&out[..n]).unwrap(), "indos dogfood\n");

        let nv = ShellSession::execute_line("version", &mut out).unwrap();
        assert!(core::str::from_utf8(&out[..nv]).unwrap().contains("Ind OS"));

        assert_eq!(ShellParser::parse_command("   "), Err(ParseError::EmptyLine));
        assert_eq!(ShellParser::parse_command("echo \"unclosed"), Err(ParseError::UnclosedQuote));
        let mut stages = [CommandInvocation::empty(); MAX_PIPELINE_STAGES];
        assert_eq!(ShellParser::parse_pipeline("ls | | cat", &mut stages), Err(ParseError::InvalidPipelineSyntax));
    }
}
