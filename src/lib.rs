use openidea_plugin::{
    Plugin, register_plugin,
    syntax::{SyntaxProvider, Token},
};
mod lexer;
mod navigation;
mod sdk;

#[derive(Default)]
pub struct Wechat;
impl Plugin for Wechat {
    fn run_command(
        &mut self,
        _: &str,
        _: &openidea_plugin::Invocation,
        _: Option<&str>,
    ) -> Result<Option<String>, openidea_plugin::Error> {
        Err("No commands registered".into())
    }
}
impl SyntaxProvider for Wechat {
    fn highlights(&mut self, language: &str, text: &str) -> Vec<Token> {
        if language == "wxml" {
            lexer::scan(text)
        } else {
            vec![]
        }
    }
}
register_plugin!(Wechat, syntax, providers, hover, diagnostics);
