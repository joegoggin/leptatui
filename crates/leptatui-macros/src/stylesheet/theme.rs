use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Ident, Result, Token, braced, parenthesized, parse::ParseStream};

use super::variable::Variable;

#[derive(Default)]
pub(super) struct Themes {
    palettes: Vec<(Ident, Vec<Variable>)>,
    selector: Option<Expr>,
}

impl Themes {
    pub(super) fn parse_directive(&mut self, input: ParseStream<'_>) -> Result<()> {
        input.parse::<Token![@]>()?;
        input.parse::<Ident>()?;
        if input.peek(syn::token::Paren) {
            if self.selector.is_some() {
                return Err(input.error("duplicate @theme selector"));
            }
            let content;
            parenthesized!(content in input);
            self.selector = Some(content.parse()?);
            if !content.is_empty() {
                return Err(content.error("expected one @theme selector expression"));
            }
            input.parse::<Token![;]>()?;
            return Ok(());
        }

        let name: Ident = input.parse()?;
        if self.palettes.iter().any(|(existing, _)| *existing == name) {
            return Err(syn::Error::new(name.span(), "duplicate @theme palette"));
        }
        let content;
        braced!(content in input);
        let mut colors = Vec::new();
        let mut names = HashSet::new();
        while !content.is_empty() {
            let color: Variable = content.parse()?;
            if !names.insert(color.name().to_string()) {
                return Err(syn::Error::new(
                    color.name().span(),
                    "duplicate @theme color",
                ));
            }
            colors.push(color);
        }
        self.palettes.push((name, colors));
        Ok(())
    }

    pub(super) fn is_empty(&self) -> bool {
        self.palettes.is_empty()
    }

    pub(super) fn has_selector(&self) -> bool {
        self.selector.is_some()
    }

    pub(super) fn expand(self, path: &TokenStream) -> Result<TokenStream> {
        let mut sheet = quote!(#path::Stylesheet::new());
        if self.is_empty() {
            if let Some(selector) = self.selector {
                return Err(syn::Error::new_spanned(
                    selector,
                    "@theme selector requires a palette",
                ));
            }
            return Ok(sheet);
        }

        let fixed = self.selector.as_ref().and_then(|selector| {
            let Expr::Path(expr) = selector else {
                return None;
            };
            let name = expr.path.get_ident().filter(|_| expr.qself.is_none())?;
            self.palettes
                .iter()
                .any(|(palette, _)| palette == name)
                .then(|| name.to_string())
        });
        for (name, colors) in self.palettes {
            let name = name.to_string();
            let mut palette = quote!(#path::ThemeVariables::new());
            for color in colors {
                let name = color.name().to_string();
                let value = color.value();
                palette = quote!((#palette).color(#name, #value));
            }
            sheet = quote!((#sheet).__theme_palette(#name, #palette));
        }

        if let Some(selector) = self.selector {
            if matches!(&selector, Expr::Path(expr) if expr.path.is_ident("system")) {
                sheet = quote!((#sheet).__system_theme());
            } else if let Some(name) = fixed {
                sheet = quote!((#sheet).__fixed_theme(#name));
            } else {
                sheet = quote!((#sheet).__select_theme(#selector));
            }
        }
        Ok(sheet)
    }
}

pub(super) fn starts_theme(input: ParseStream<'_>) -> bool {
    let fork = input.fork();
    fork.parse::<Token![@]>().is_ok() && fork.parse::<Ident>().is_ok_and(|name| name == "theme")
}

#[cfg(test)]
mod tests {
    use super::super::root::StylesheetRoot;
    use quote::quote;

    #[test]
    fn rejects_invalid_theme_directives() {
        for (source, message) in [
            (
                quote!(@theme dark {} @theme dark {}),
                "duplicate @theme palette",
            ),
            (
                quote!(@theme dark { $text: Color::White; $text: Color::Black; }),
                "duplicate @theme color",
            ),
            (
                quote!(@theme (system); @theme (signal); @theme dark {}),
                "duplicate @theme selector",
            ),
            (
                quote!(@theme (system);),
                "@theme selector requires a palette",
            ),
        ] {
            let result = syn::parse2::<StylesheetRoot>(source).and_then(StylesheetRoot::expand);
            assert_eq!(result.unwrap_err().to_string(), message);
        }
    }
}
