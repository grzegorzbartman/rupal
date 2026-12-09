//! `#[service]`.

use crate::paths::crate_root;
use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{FnArg, Ident, ItemFn, LitInt, LitStr, Path, ReturnType, Token, Type, parse_macro_input};

pub(crate) fn service(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as ServiceArgs);
    let func = parse_macro_input!(item as ItemFn);
    match expand(&args, &func) {
        Ok(tokens) => tokens.into(),
        Err(err) => {
            let err = err.to_compile_error();
            quote!(#func #err).into()
        }
    }
}

struct ServiceArgs {
    service: Path,
    replace: bool,
    decorates: bool,
    priority: Option<LitInt>,
    module: Option<LitStr>,
}

impl Parse for ServiceArgs {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let service: Path = input.parse()?;
        let mut args = Self {
            service,
            replace: false,
            decorates: false,
            priority: None,
            module: None,
        };
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: Ident = input.parse()?;
            match key.to_string().as_str() {
                "replace" => args.replace = true,
                "decorates" => args.decorates = true,
                "priority" => {
                    input.parse::<Token![=]>()?;
                    args.priority = Some(input.parse()?);
                }
                "module" => {
                    input.parse::<Token![=]>()?;
                    args.module = Some(input.parse()?);
                }
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        "unknown argument: use `replace`, `decorates`, `priority = N` or `module = \"...\"`",
                    ));
                }
            }
        }
        if !input.is_empty() {
            return Err(input.error("expected `,`"));
        }
        if args.replace && args.decorates {
            return Err(syn::Error::new_spanned(
                &args.service,
                "a provider either defines (`replace`) or decorates a service, not both",
            ));
        }
        if args.priority.is_some() && !args.decorates {
            return Err(syn::Error::new_spanned(
                &args.service,
                "`priority` is the decoration priority: add `decorates`",
            ));
        }
        Ok(args)
    }
}

/// The last path segment of the return type, if it is a plain path.
fn return_kind(ret: &ReturnType) -> syn::Result<Option<String>> {
    match ret {
        ReturnType::Default => Err(syn::Error::new_spanned(
            ret,
            "a service constructor returns the service: `-> T`, `-> Result<T, E>` or `-> Arc<T>`",
        )),
        ReturnType::Type(_, ty) => Ok(match ty.as_ref() {
            Type::Path(p) => p.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        }),
    }
}

fn expand(args: &ServiceArgs, func: &ItemFn) -> syn::Result<TokenStream2> {
    let sig = &func.sig;
    if let Some(asyncness) = &sig.asyncness {
        return Err(syn::Error::new_spanned(
            asyncness,
            "service constructors are not async",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(syn::Error::new_spanned(
            &sig.generics,
            "service constructors cannot be generic",
        ));
    }
    let mut types: Vec<&Type> = Vec::new();
    for input in &sig.inputs {
        match input {
            FnArg::Receiver(r) => {
                return Err(syn::Error::new_spanned(
                    r,
                    "#[service] goes on a free function, not a method",
                ));
            }
            FnArg::Typed(pat) => types.push(&pat.ty),
        }
    }
    let root = crate_root("rupal-service", "service");
    let service = &args.service;
    let ident = &sig.ident;
    let module = crate::module_expr(&quote!(#root::__private::ModuleName), args.module.as_ref());
    let identifier = quote!(::core::concat!(
        ::core::module_path!(),
        "::",
        ::core::stringify!(#ident)
    ));

    let injected = if args.decorates {
        if types.is_empty() {
            return Err(syn::Error::new_spanned(
                sig,
                "a decorator takes the inner service as its first parameter (`inner: Arc<dyn Trait>`)",
            ));
        }
        types.remove(0);
        let rest = types
            .iter()
            .map(|ty| quote!(<#ty as #root::FromContainer>::from_container(container)?));
        quote!(inner #(, #rest)*)
    } else {
        let all = types
            .iter()
            .map(|ty| quote!(<#ty as #root::FromContainer>::from_container(container)?));
        quote!(#(#all),*)
    };

    let kind = return_kind(&sig.output)?;
    let call = match kind.as_deref() {
        Some("Result") => quote!(#ident(#injected)?),
        _ => quote!(#ident(#injected)),
    };
    let wrap = match kind.as_deref() {
        Some("Arc") => quote!(value),
        _ => quote!(::std::sync::Arc::new(value)),
    };

    let (params, provider) = if args.decorates {
        let priority = args
            .priority
            .as_ref()
            .map_or_else(|| quote!(0), |p| quote!(#p));
        (
            quote!(container: &#root::ServiceContainer, inner: #root::Instance<#service>),
            quote!(#root::ServiceProvider::<#service>::decorate(#module, #identifier, #priority, __rupal_create)),
        )
    } else {
        let replace = args.replace;
        (
            quote!(container: &#root::ServiceContainer),
            quote!(#root::ServiceProvider::<#service>::define(#module, #identifier, #replace, __rupal_create)),
        )
    };

    Ok(quote! {
        #func

        const _: () = {
            #[allow(unused_variables)]
            fn __rupal_create(#params) -> ::core::result::Result<#root::Instance<#service>, #root::ServiceError> {
                let value = #call;
                let instance: #root::Instance<#service> = #wrap;
                ::core::result::Result::Ok(instance)
            }

            #root::__private::inventory::submit! {
                #service(#provider)
            }
        };
    })
}
