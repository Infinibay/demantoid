mod expr;
mod implicit_it;
mod items;
mod parser;
mod patterns;
mod stmts;
mod types;

#[cfg(test)]
mod tests;

use demantoid_ast::{Diagnostic, Program};
use demantoid_lexer::tokenize;

use crate::parser::Parser;

pub fn parse_str(src: &str) -> Result<Program, Vec<Diagnostic>> {
    let tokens = tokenize(src)?;
    let mut parser = Parser::new(tokens);
    let program = parser.parse_program();
    if parser.errors.is_empty() {
        Ok(program)
    } else {
        Err(parser.errors)
    }
}
