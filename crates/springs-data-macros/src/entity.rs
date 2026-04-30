use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, Type};

use crate::{extract_attr_string, has_attr, placeholder, pluralize, snake_case};

pub(crate) fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let struct_name = input.ident.clone();

    let table = extract_attr_string(&input.attrs, "table")
        .unwrap_or_else(|| pluralize(&snake_case(&struct_name.to_string())));

    let Data::Struct(ds) = &input.data else {
        return Err(syn::Error::new_spanned(
            &struct_name,
            "springs-data: #[derive(Entity)] requires a struct",
        ));
    };
    let Fields::Named(named) = &ds.fields else {
        return Err(syn::Error::new_spanned(
            &struct_name,
            "springs-data: #[derive(Entity)] requires named fields",
        ));
    };

    let mut id_field: Option<(Ident, Type)> = None;
    let mut other_fields: Vec<(Ident, Type)> = Vec::new();
    let mut all_field_idents: Vec<Ident> = Vec::new();

    for field in &named.named {
        let ident = field
            .ident
            .clone()
            .ok_or_else(|| syn::Error::new_spanned(field, "springs-data: unnamed field"))?;
        all_field_idents.push(ident.clone());
        if has_attr(&field.attrs, "id") {
            if id_field.is_some() {
                return Err(syn::Error::new_spanned(
                    field,
                    "springs-data: only one #[id] field allowed",
                ));
            }
            id_field = Some((ident, field.ty.clone()));
        } else {
            other_fields.push((ident, field.ty.clone()));
        }
    }

    let (id_ident, id_ty) = id_field.ok_or_else(|| {
        syn::Error::new_spanned(
            &struct_name,
            "springs-data: #[derive(Entity)] requires one field marked #[id]",
        )
    })?;

    let id_col = id_ident.to_string();
    let all_columns: Vec<String> = all_field_idents.iter().map(|i| i.to_string()).collect();
    let other_columns: Vec<String> = other_fields.iter().map(|(i, _)| i.to_string()).collect();

    let column_csv = all_columns.join(", ");

    let insert_placeholders: Vec<String> =
        (0..all_columns.len()).map(placeholder).collect();
    let insert_ph_csv = insert_placeholders.join(", ");

    let id_ph = placeholder(0);
    let id_ph_for_paged_offset = placeholder(0);
    let id_ph_for_paged_limit = placeholder(1);

    let update_set: Vec<String> = other_columns
        .iter()
        .enumerate()
        .map(|(i, c)| format!("{} = {}", c, placeholder(i)))
        .collect();
    let update_set_csv = update_set.join(", ");
    let update_id_ph = placeholder(other_columns.len());

    let select_all = format!("SELECT {column_csv} FROM {table}");
    let select_by_id = format!("SELECT {column_csv} FROM {table} WHERE {id_col} = {id_ph}");
    let count_sql = format!("SELECT COUNT(*) FROM {table}");
    let exists_by_id_sql =
        format!("SELECT EXISTS(SELECT 1 FROM {table} WHERE {id_col} = {id_ph})");
    let delete_by_id_sql = format!("DELETE FROM {table} WHERE {id_col} = {id_ph}");
    let insert_sql = format!("INSERT INTO {table} ({column_csv}) VALUES ({insert_ph_csv})");
    let update_sql =
        format!("UPDATE {table} SET {update_set_csv} WHERE {id_col} = {update_id_ph}");
    let select_paged_sql = format!(
        "SELECT {column_csv} FROM {table} ORDER BY {id_col} LIMIT {limit} OFFSET {offset}",
        limit = id_ph_for_paged_limit,
        offset = id_ph_for_paged_offset,
    );

    let other_field_idents: Vec<&Ident> = other_fields.iter().map(|(i, _)| i).collect();

    let helper_impl = build_helpers(
        &struct_name,
        &id_ident,
        &id_ty,
        &all_field_idents,
        &other_field_idents,
    );

    let expanded = quote! {
        impl ::springs_data::Entity for #struct_name {
            type Id = #id_ty;

            const TABLE: &'static str = #table;
            const ID_COLUMN: &'static str = #id_col;
            const COLUMNS: &'static [&'static str] = &[#(#all_columns),*];

            const SELECT_ALL: &'static str = #select_all;
            const SELECT_BY_ID: &'static str = #select_by_id;
            const COUNT: &'static str = #count_sql;
            const EXISTS_BY_ID: &'static str = #exists_by_id_sql;
            const DELETE_BY_ID: &'static str = #delete_by_id_sql;
            const INSERT: &'static str = #insert_sql;
            const UPDATE: &'static str = #update_sql;
            const SELECT_PAGED: &'static str = #select_paged_sql;
        }

        #helper_impl
    };

    Ok(expanded)
}

fn build_helpers(
    struct_name: &Ident,
    id_ident: &Ident,
    id_ty: &Type,
    all_idents: &[Ident],
    update_idents: &[&Ident],
) -> TokenStream2 {
    let bind_all_vec: Vec<TokenStream2> = all_idents
        .iter()
        .map(|i| quote! { let q = q.bind(self.#i.clone()); })
        .collect();
    let bind_all_a = bind_all_vec.clone();
    let bind_all_b = bind_all_vec;

    let bind_update_vec: Vec<TokenStream2> = update_idents
        .iter()
        .map(|i| quote! { let q = q.bind(self.#i.clone()); })
        .collect();
    let bind_update_a = bind_update_vec.clone();
    let bind_update_b = bind_update_vec;

    quote! {
        impl #struct_name {
            #[doc(hidden)]
            pub async fn __springs_insert(
                &self,
                pool: &::springs_data::Pool,
            ) -> ::std::result::Result<(), ::springs_data::sqlx::Error> {
                use ::springs_data::Entity as _;
                if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    let q = ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::INSERT);
                    #(#bind_all_a)*
                    q.execute(&mut **__h).await?;
                } else {
                    let q = ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::INSERT);
                    #(#bind_all_b)*
                    q.execute(pool).await?;
                }
                Ok(())
            }

            #[doc(hidden)]
            pub async fn __springs_update(
                &self,
                pool: &::springs_data::Pool,
            ) -> ::std::result::Result<(), ::springs_data::sqlx::Error> {
                if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    let q = ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::UPDATE);
                    #(#bind_update_a)*
                    let q = q.bind(self.#id_ident.clone());
                    q.execute(&mut **__h).await?;
                } else {
                    let q = ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::UPDATE);
                    #(#bind_update_b)*
                    let q = q.bind(self.#id_ident.clone());
                    q.execute(pool).await?;
                }
                Ok(())
            }

            #[doc(hidden)]
            pub async fn __springs_find_by_id(
                pool: &::springs_data::Pool,
                id: #id_ty,
            ) -> ::std::result::Result<::std::option::Option<Self>, ::springs_data::sqlx::Error> {
                if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_BY_ID)
                        .bind(id)
                        .fetch_optional(&mut **__h)
                        .await
                } else {
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_BY_ID)
                        .bind(id)
                        .fetch_optional(pool)
                        .await
                }
            }

            #[doc(hidden)]
            pub async fn __springs_find_all(
                pool: &::springs_data::Pool,
            ) -> ::std::result::Result<::std::vec::Vec<Self>, ::springs_data::sqlx::Error> {
                if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_ALL)
                        .fetch_all(&mut **__h)
                        .await
                } else {
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_ALL)
                        .fetch_all(pool)
                        .await
                }
            }

            #[doc(hidden)]
            pub async fn __springs_delete_by_id(
                pool: &::springs_data::Pool,
                id: #id_ty,
            ) -> ::std::result::Result<u64, ::springs_data::sqlx::Error> {
                let result = if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::DELETE_BY_ID)
                        .bind(id)
                        .execute(&mut **__h)
                        .await?
                } else {
                    ::springs_data::sqlx::query(<Self as ::springs_data::Entity>::DELETE_BY_ID)
                        .bind(id)
                        .execute(pool)
                        .await?
                };
                Ok(result.rows_affected())
            }

            #[doc(hidden)]
            pub async fn __springs_count(
                pool: &::springs_data::Pool,
            ) -> ::std::result::Result<i64, ::springs_data::sqlx::Error> {
                let row: (i64,) = if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query_as(<Self as ::springs_data::Entity>::COUNT)
                        .fetch_one(&mut **__h)
                        .await?
                } else {
                    ::springs_data::sqlx::query_as(<Self as ::springs_data::Entity>::COUNT)
                        .fetch_one(pool)
                        .await?
                };
                Ok(row.0)
            }

            #[doc(hidden)]
            pub async fn __springs_exists_by_id(
                pool: &::springs_data::Pool,
                id: #id_ty,
            ) -> ::std::result::Result<bool, ::springs_data::sqlx::Error> {
                let row: (i64,) = if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query_as(<Self as ::springs_data::Entity>::EXISTS_BY_ID)
                        .bind(id)
                        .fetch_one(&mut **__h)
                        .await?
                } else {
                    ::springs_data::sqlx::query_as(<Self as ::springs_data::Entity>::EXISTS_BY_ID)
                        .bind(id)
                        .fetch_one(pool)
                        .await?
                };
                Ok(row.0 != 0)
            }

            #[doc(hidden)]
            pub async fn __springs_paged(
                pool: &::springs_data::Pool,
                page: ::springs_data::Pageable,
            ) -> ::std::result::Result<::std::vec::Vec<Self>, ::springs_data::sqlx::Error> {
                if ::springs_data::transactional::has_active_tx() {
                    let mut __h = ::springs_data::transactional::tx().await?;
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_PAGED)
                        .bind(page.limit())
                        .bind(page.offset())
                        .fetch_all(&mut **__h)
                        .await
                } else {
                    ::springs_data::sqlx::query_as::<_, Self>(<Self as ::springs_data::Entity>::SELECT_PAGED)
                        .bind(page.limit())
                        .bind(page.offset())
                        .fetch_all(pool)
                        .await
                }
            }
        }
    }
}
