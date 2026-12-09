//! `#[plugin]`.

use crate::paths::crate_root;
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Expr, Ident, Item, LitStr, Path, Token, parse_macro_input};

pub(crate) fn plugin(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as PluginArgs);
    let item = parse_macro_input!(item as Item);
    match expand(&args, &item) {
        Ok(tokens) => tokens.into(),
        Err(err) => {
            let err = err.to_compile_error();
            quote!(#item #err).into()
        }
    }
}

struct PluginArgs {
    plugin_type: Path,
    id: Option<LitStr>,
    definition: Option<Expr>,
    deriver: Option<Path>,
    module: Option<LitStr>,
}

impl Parse for PluginArgs {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let plugin_type: Path = input.parse()?;
        let mut args = Self {
            plugin_type,
            id: None,
            definition: None,
            deriver: None,
            module: None,
        };
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let duplicate = || syn::Error::new(key.span(), format!("duplicate `{key}`"));
            match key.to_string().as_str() {
                "id" if args.id.is_none() => args.id = Some(input.parse()?),
                "definition" if args.definition.is_none() => args.definition = Some(input.parse()?),
                "deriver" if args.deriver.is_none() => args.deriver = Some(input.parse()?),
                "module" if args.module.is_none() => args.module = Some(input.parse()?),
                "id" | "definition" | "deriver" | "module" => return Err(duplicate()),
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        "unknown argument: use `id = \"...\"`, `definition = ...`, `deriver = path` or `module = \"...\"`",
                    ));
                }
            }
        }
        if !input.is_empty() {
            return Err(input.error("expected `,`"));
        }
        Ok(args)
    }
}

fn expand(args: &PluginArgs, item: &Item) -> syn::Result<TokenStream2> {
    let (ident, generics) = match item {
        Item::Struct(s) => (&s.ident, &s.generics),
        Item::Enum(e) => (&e.ident, &e.generics),
        _ => {
            return Err(syn::Error::new_spanned(
                item,
                "#[plugin] goes on a struct or an enum that implements `CreatePlugin`",
            ));
        }
    };
    if !generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            generics,
            "a plugin type cannot be generic",
        ));
    }
    let plugin_type = &args.plugin_type;
    let id = args
        .id
        .as_ref()
        .ok_or_else(|| syn::Error::new_spanned(plugin_type, "missing `id = \"...\"`"))?;
    if id.value().is_empty() || id.value().contains(':') {
        return Err(syn::Error::new_spanned(
            id,
            "a plugin ID is not empty and has no `:` (derivative IDs come from the deriver)",
        ));
    }
    let definition = args.definition.as_ref().ok_or_else(|| {
        syn::Error::new_spanned(
            plugin_type,
            "missing `definition = ...` (a constant of the plugin type's definition struct)",
        )
    })?;
    let root = crate_root("rupal-plugin", "plugin");
    let module = crate::module_expr(&quote!(#root::__private::ModuleName), args.module.as_ref());
    let deriver = match &args.deriver {
        Some(path) => quote!(::core::option::Option::Some(#path)),
        None => quote!(::core::option::Option::None),
    };

    Ok(quote! {
        #item

        const _: () = {
            fn __rupal_create(
                args: #root::CreateArgs<'_, #plugin_type>,
            ) -> ::core::result::Result<
                ::std::boxed::Box<<#plugin_type as #root::PluginType>::Instance>,
                #root::PluginError,
            > {
                let plugin = <#ident as #root::CreatePlugin<#plugin_type>>::create(args)?;
                let boxed: ::std::boxed::Box<<#plugin_type as #root::PluginType>::Instance> =
                    ::std::boxed::Box::new(plugin);
                ::core::result::Result::Ok(boxed)
            }

            #root::__private::inventory::submit! {
                #plugin_type(#root::PluginRegistration::<#plugin_type>::new(
                    #module,
                    #id,
                    ::core::concat!(::core::module_path!(), "::", ::core::stringify!(#ident)),
                    #definition,
                    __rupal_create,
                    #deriver,
                ))
            }
        };
    })
}
