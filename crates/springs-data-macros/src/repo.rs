use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{DeriveInput, Meta, Type};

pub(crate) fn expand(input: DeriveInput) -> syn::Result<TokenStream2> {
    let struct_name = input.ident.clone();

    let mut entity_ty: Option<Type> = None;
    for attr in &input.attrs {
        if !attr.path().is_ident("entity") {
            continue;
        }
        if let Meta::List(list) = &attr.meta {
            let parsed: Type = list.parse_args()?;
            entity_ty = Some(parsed);
        }
    }
    let entity_ty = entity_ty.ok_or_else(|| {
        syn::Error::new_spanned(
            &struct_name,
            "springs-data: #[derive(Repository)] requires #[entity(EntityType)]",
        )
    })?;

    let expanded = quote! {
        #[::springs_data::async_trait]
        impl ::springs_data::Repository<#entity_ty, <#entity_ty as ::springs_data::Entity>::Id>
            for #struct_name
        {
            async fn save(
                &self,
                entity: #entity_ty,
            ) -> ::std::result::Result<#entity_ty, ::springs_data::DataError> {
                entity.__springs_insert(&self.pool).await?;
                Ok(entity)
            }

            async fn find_by_id(
                &self,
                id: <#entity_ty as ::springs_data::Entity>::Id,
            ) -> ::std::result::Result<::std::option::Option<#entity_ty>, ::springs_data::DataError> {
                Ok(<#entity_ty>::__springs_find_by_id(&self.pool, id).await?)
            }

            async fn find_all(
                &self,
            ) -> ::std::result::Result<::std::vec::Vec<#entity_ty>, ::springs_data::DataError> {
                Ok(<#entity_ty>::__springs_find_all(&self.pool).await?)
            }

            async fn delete_by_id(
                &self,
                id: <#entity_ty as ::springs_data::Entity>::Id,
            ) -> ::std::result::Result<(), ::springs_data::DataError> {
                <#entity_ty>::__springs_delete_by_id(&self.pool, id).await?;
                Ok(())
            }

            async fn count(&self) -> ::std::result::Result<i64, ::springs_data::DataError> {
                Ok(<#entity_ty>::__springs_count(&self.pool).await?)
            }

            async fn exists_by_id(
                &self,
                id: <#entity_ty as ::springs_data::Entity>::Id,
            ) -> ::std::result::Result<bool, ::springs_data::DataError> {
                Ok(<#entity_ty>::__springs_exists_by_id(&self.pool, id).await?)
            }

            async fn find_all_paged(
                &self,
                page: ::springs_data::Pageable,
            ) -> ::std::result::Result<::springs_data::Page<#entity_ty>, ::springs_data::DataError> {
                let content = <#entity_ty>::__springs_paged(&self.pool, page).await?;
                let total = <#entity_ty>::__springs_count(&self.pool).await?;
                Ok(::springs_data::Page::new(content, page, total))
            }
        }
    };

    Ok(expanded)
}
