//! `#[hook]`.

use crate::paths::crate_root;
use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{Ident, ItemFn, LitStr, Path, Token, parenthesized, parse_macro_input};

pub(crate) fn hook(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as HookArgs);
    let func = parse_macro_input!(item as ItemFn);
    match expand_hook(&args, &func) {
        Ok(tokens) => tokens.into(),
        Err(err) => {
            let err = err.to_compile_error();
            quote!(#func #err).into()
        }
    }
}

struct HookArgs {
    hook: Path,
    order: Option<OrderArg>,
    module: Option<LitStr>,
}

enum OrderArg {
    First,
    Last,
    Before(Vec<Ident>, Vec<LitStr>),
    After(Vec<Ident>, Vec<LitStr>),
}

enum Target {
    Module(Ident),
    Identifier(LitStr),
}

impl Parse for Target {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        if input.peek(LitStr) {
            Ok(Self::Identifier(input.parse()?))
        } else {
            Ok(Self::Module(input.parse()?))
        }
    }
}

impl Parse for HookArgs {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let hook: Path = input.parse()?;
        let mut order = None;
        let mut module = None;
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            match key.to_string().as_str() {
                "order" => {
                    if order.is_some() {
                        return Err(syn::Error::new(key.span(), "duplicate `order`"));
                    }
                    order = Some(parse_order(input)?);
                }
                "module" => {
                    if module.is_some() {
                        return Err(syn::Error::new(key.span(), "duplicate `module`"));
                    }
                    module = Some(input.parse()?);
                }
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        "unknown argument: use `order = ...` or `module = \"...\"`",
                    ));
                }
            }
        }
        if !input.is_empty() {
            return Err(input.error("expected `,`"));
        }
        Ok(Self {
            hook,
            order,
            module,
        })
    }
}

fn parse_order(input: ParseStream<'_>) -> syn::Result<OrderArg> {
    let kind: Ident = input.parse()?;
    match kind.to_string().as_str() {
        "first" => Ok(OrderArg::First),
        "last" => Ok(OrderArg::Last),
        "before" | "after" => {
            let content;
            parenthesized!(content in input);
            let targets = Punctuated::<Target, Token![,]>::parse_terminated(&content)?;
            let mut modules = Vec::new();
            let mut identifiers = Vec::new();
            for target in targets {
                match target {
                    Target::Module(m) => modules.push(m),
                    Target::Identifier(i) => identifiers.push(i),
                }
            }
            if modules.is_empty() && identifiers.is_empty() {
                // Drupal RelativeOrderBase throws a LogicException here.
                return Err(syn::Error::new(
                    kind.span(),
                    "`before(...)` and `after(...)` need at least one module or identifier",
                ));
            }
            if kind == "before" {
                Ok(OrderArg::Before(modules, identifiers))
            } else {
                Ok(OrderArg::After(modules, identifiers))
            }
        }
        _ => Err(syn::Error::new(
            kind.span(),
            "unknown order: use `first`, `last`, `before(...)` or `after(...)`",
        )),
    }
}

fn expand_hook(args: &HookArgs, func: &ItemFn) -> syn::Result<TokenStream2> {
    let sig = &func.sig;
    if let Some(asyncness) = &sig.asyncness {
        return Err(syn::Error::new_spanned(
            asyncness,
            "hook implementations are not async",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &sig.generics,
            "hook implementations cannot be generic",
        ));
    }
    if let Some(syn::FnArg::Receiver(receiver)) = sig.inputs.first() {
        return Err(syn::Error::new_spanned(
            receiver,
            "#[hook] goes on a free function, not a method",
        ));
    }

    let root = crate_root("rupal-hook", "hook");
    let hook = &args.hook;
    let ident = &sig.ident;
    let module = crate::module_expr(&quote!(#root::ModuleName), args.module.as_ref());
    let order = match &args.order {
        None => quote!(::core::option::Option::None),
        Some(OrderArg::First) => quote!(::core::option::Option::Some(#root::Order::First)),
        Some(OrderArg::Last) => quote!(::core::option::Option::Some(#root::Order::Last)),
        Some(OrderArg::Before(modules, ids)) => relative(&root, quote!(Before), modules, ids),
        Some(OrderArg::After(modules, ids)) => relative(&root, quote!(After), modules, ids),
    };

    Ok(quote! {
        #func

        #root::__private::inventory::submit! {
            #hook(#root::HookImplementation::<#hook>::new(
                #module,
                ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#ident)),
                #order,
                #ident,
            ))
        }
    })
}

fn relative(
    root: &TokenStream2,
    variant: TokenStream2,
    modules: &[Ident],
    identifiers: &[LitStr],
) -> TokenStream2 {
    let modules = modules
        .iter()
        .map(|m| LitStr::new(&m.to_string(), Span::call_site()));
    quote! {
        ::core::option::Option::Some(#root::Order::#variant {
            modules: &[#(#modules),*],
            identifiers: &[#(#identifiers),*],
        })
    }
}
