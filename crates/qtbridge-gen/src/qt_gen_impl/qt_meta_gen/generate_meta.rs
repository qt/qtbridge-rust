// Copyright (C) 2025 The Qt Company Ltd.
// SPDX-License-Identifier: LicenseRef-Qt-Commercial OR LGPL-3.0-only

use quote::{ToTokens, quote};
use proc_macro2::TokenStream;

use crate::qt_gen_impl::qt_meta_gen;
use qt_meta_gen::traits::MetaRegistration;
use qt_meta_gen::{QClassInfo, QPropertyInfo, QSignalInfo, QSlotInfo};

pub struct QMetaInfoContext<'a> {
    pub struct_ident: &'a syn::Ident,
    pub generics: &'a syn::Generics,
    pub signals: &'a [QSignalInfo],
    pub slots: &'a [QSlotInfo],
    pub properties: &'a [QPropertyInfo],
    pub class_infos: &'a [QClassInfo],
}

pub fn generate_qmetainfo_trait_impl(ctx: &QMetaInfoContext) -> syn::Result<syn::ItemImpl> {
    let signals_meta_reg = generate_meta_registration(ctx.signals);
    let slots_meta_reg = generate_meta_registration(ctx.slots);
    let properties_meta_reg = generate_properties_meta_registration(ctx.properties, ctx.signals)?;
    let class_infos_reg = generate_meta_registration(ctx.class_infos);

    let struct_ident = &ctx.struct_ident;
    let (impl_generics, type_generics, where_clause) = &ctx.generics.split_for_impl();

    let code = quote! {
        unsafe impl #impl_generics qtbridge::qtbridge_runtime::QMetaInfo for #struct_ident #type_generics #where_clause {
            fn build_dynamic_meta_type(mut meta_obj: std::pin::Pin<&mut qtbridge::qtbridge_runtime::DynamicMetaObjectBuilder>) {
                use qtbridge::qtbridge_runtime::{QMetaTypeCompatible, QMetaTypeGet, QProperty};
                use qtbridge::qtbridge_type_lib;
                use qtbridge_type_lib::QMetaType;
                #signals_meta_reg
                #slots_meta_reg
                #properties_meta_reg
                #class_infos_reg

                meta_obj.as_mut().end_meta_registration();
            }
        }
    };
    syn::parse2(code)
}

fn generate_meta_registration<T: MetaRegistration>(items: &[T]) -> TokenStream {
    items.iter().map(MetaRegistration::emit).collect()
}

fn generate_properties_meta_registration(properties: &[QPropertyInfo], signals: &[QSignalInfo]) -> syn::Result<TokenStream> {
    let mut result = TokenStream::new();

    for property in properties {
        let mut signal = None;
        if let Some(notify_signal) = property.get_notify_signal() {
            signal = signals.iter().find(|s| s.get_rust_name() == *notify_signal);
            if signal.is_none() {
                return Err(syn::Error::new(notify_signal.span(), format!("Failed to find signal with name '{notify_signal}'")));
            }
        }
        let register_property = property.get_meta_registration_code(signal)?;
        register_property.to_tokens(&mut result);
    }

    Ok(result)
}
