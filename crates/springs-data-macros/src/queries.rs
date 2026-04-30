use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{spanned::Spanned, Block, FnArg, ImplItem, ItemImpl, Pat, ReturnType, Type};

use crate::placeholder;

pub(crate) fn expand(attr: TokenStream2, mut input: ItemImpl) -> syn::Result<TokenStream2> {
    let entity_ty = parse_entity_attr(attr)?;

    for item in input.items.iter_mut() {
        if let ImplItem::Fn(method) = item {
            let mut is_query = false;
            method.attrs.retain(|a| {
                if a.path().is_ident("query") {
                    is_query = true;
                    false
                } else {
                    true
                }
            });
            if !is_query {
                continue;
            }

            let body = build_body(&entity_ty, method)?;
            method.block = body;
        }
    }

    Ok(quote! { #input })
}

fn parse_entity_attr(attr: TokenStream2) -> syn::Result<Type> {
    let parser = |input: syn::parse::ParseStream| -> syn::Result<Type> {
        let key: syn::Ident = input.parse()?;
        if key != "entity" {
            return Err(syn::Error::new(key.span(), "expected `entity = Type`"));
        }
        let _: syn::Token![=] = input.parse()?;
        let ty: Type = input.parse()?;
        Ok(ty)
    };
    syn::parse::Parser::parse2(parser, attr)
}

fn build_body(entity_ty: &Type, method: &syn::ImplItemFn) -> syn::Result<Block> {
    let fn_name = method.sig.ident.to_string();
    let parsed = parse_method_name(&fn_name).ok_or_else(|| {
        syn::Error::new_spanned(
            &method.sig.ident,
            format!(
                "springs-data: cannot derive query from method name `{fn_name}`. \
                 Supported in v0.1: find_by_<field>, find_by_<field>_and_<field>, delete_by_<field>"
            ),
        )
    })?;

    let return_kind = classify_return(&method.sig.output)?;

    let arg_idents = collect_arg_idents(&method.sig)?;
    if arg_idents.len() != parsed.fields.len() {
        return Err(syn::Error::new_spanned(
            &method.sig,
            format!(
                "springs-data: method `{}` references {} field(s) but takes {} argument(s) after &self",
                fn_name,
                parsed.fields.len(),
                arg_idents.len()
            ),
        ));
    }

    let where_clauses: Vec<String> = parsed
        .fields
        .iter()
        .enumerate()
        .map(|(i, f)| format!("{} = {}", f, placeholder(i)))
        .collect();
    let where_sql = where_clauses.join(" AND ");

    let bindings: Vec<TokenStream2> = arg_idents
        .iter()
        .map(|id| quote! { let __q = __q.bind(#id.clone()); })
        .collect();
    let bindings_a = bindings.clone();
    let bindings_b = bindings;

    let fetch_call = match return_kind {
        ReturnKind::Optional => quote! { __q.fetch_optional(&self.pool).await? },
        ReturnKind::Vec => quote! { __q.fetch_all(&self.pool).await? },
        ReturnKind::Unit => quote! { __q.execute(&self.pool).await?; () },
    };

    let fetch_call_tx = match return_kind {
        ReturnKind::Optional => quote! { __q.fetch_optional(&mut **__h).await? },
        ReturnKind::Vec => quote! { __q.fetch_all(&mut **__h).await? },
        ReturnKind::Unit => quote! { __q.execute(&mut **__h).await?; () },
    };

    let final_expr = match return_kind {
        ReturnKind::Optional | ReturnKind::Vec => quote! { Ok(__result) },
        ReturnKind::Unit => quote! { Ok(()) },
    };

    let sql_format = match parsed.kind {
        QueryKind::Find => {
            quote! {
                format!(
                    "SELECT {} FROM {} WHERE {}",
                    <#entity_ty as ::springs_data::Entity>::COLUMNS.join(", "),
                    <#entity_ty as ::springs_data::Entity>::TABLE,
                    #where_sql,
                )
            }
        }
        QueryKind::Delete => {
            quote! {
                format!(
                    "DELETE FROM {} WHERE {}",
                    <#entity_ty as ::springs_data::Entity>::TABLE,
                    #where_sql,
                )
            }
        }
    };

    let typed_query = match return_kind {
        ReturnKind::Optional | ReturnKind::Vec => {
            quote! { ::springs_data::sqlx::query_as::<_, #entity_ty>(&__sql) }
        }
        ReturnKind::Unit => {
            quote! { ::springs_data::sqlx::query(&__sql) }
        }
    };

    let typed_query_a = typed_query.clone();
    let typed_query_b = typed_query;
    let final_expr_a = final_expr.clone();
    let final_expr_b = final_expr;

    let body: Block = syn::parse2(quote! {{
        let __sql: ::std::string::String = #sql_format;
        if ::springs_data::transactional::has_active_tx() {
            let mut __h = ::springs_data::transactional::tx().await?;
            let __q = #typed_query_a;
            #(#bindings_a)*
            let __result = #fetch_call_tx;
            #final_expr_a
        } else {
            let __q = #typed_query_b;
            #(#bindings_b)*
            let __result = #fetch_call;
            #final_expr_b
        }
    }})?;

    Ok(body)
}

#[derive(Debug)]
enum QueryKind {
    Find,
    Delete,
}

#[derive(Debug)]
struct ParsedMethod {
    kind: QueryKind,
    fields: Vec<String>,
}

fn parse_method_name(name: &str) -> Option<ParsedMethod> {
    let (kind, rest) = if let Some(r) = name.strip_prefix("find_by_") {
        (QueryKind::Find, r)
    } else if let Some(r) = name.strip_prefix("delete_by_") {
        (QueryKind::Delete, r)
    } else {
        return None;
    };

    if rest.is_empty() {
        return None;
    }

    let fields: Vec<String> = rest.split("_and_").map(|s| s.to_string()).collect();
    if fields.iter().any(|f| f.is_empty()) {
        return None;
    }
    Some(ParsedMethod { kind, fields })
}

#[derive(Debug, Clone, Copy)]
enum ReturnKind {
    Optional,
    Vec,
    Unit,
}

fn classify_return(ret: &ReturnType) -> syn::Result<ReturnKind> {
    let ty = match ret {
        ReturnType::Default => {
            return Err(syn::Error::new(
                ret.span(),
                "springs-data: query method must return Result<Option<E>>, Result<Vec<E>>, or Result<()>",
            ));
        }
        ReturnType::Type(_, ty) => ty,
    };
    let inner = unwrap_result(ty).ok_or_else(|| {
        syn::Error::new_spanned(
            ty,
            "springs-data: query method must return Result<...>",
        )
    })?;

    if let Type::Path(tp) = &inner {
        if let Some(seg) = tp.path.segments.last() {
            if seg.ident == "Option" {
                return Ok(ReturnKind::Optional);
            }
            if seg.ident == "Vec" {
                return Ok(ReturnKind::Vec);
            }
        }
    }
    if let Type::Tuple(t) = &inner {
        if t.elems.is_empty() {
            return Ok(ReturnKind::Unit);
        }
    }
    Err(syn::Error::new_spanned(
        inner,
        "springs-data: query result must be Option<E>, Vec<E>, or ()",
    ))
}

fn unwrap_result(ty: &Type) -> Option<Type> {
    let Type::Path(tp) = ty else {
        return None;
    };
    let seg = tp.path.segments.last()?;
    if seg.ident != "Result" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &seg.arguments else {
        return None;
    };
    let first = args.args.first()?;
    if let syn::GenericArgument::Type(t) = first {
        Some(t.clone())
    } else {
        None
    }
}

fn collect_arg_idents(sig: &syn::Signature) -> syn::Result<Vec<syn::Ident>> {
    let mut out = Vec::new();
    for arg in sig.inputs.iter() {
        match arg {
            FnArg::Receiver(_) => {}
            FnArg::Typed(pat) => {
                if let Pat::Ident(pi) = &*pat.pat {
                    out.push(pi.ident.clone());
                } else {
                    return Err(syn::Error::new_spanned(
                        &pat.pat,
                        "springs-data: query method args must be simple identifiers",
                    ));
                }
            }
        }
    }
    Ok(out)
}
