//! A Google Doc or Sheet as a block (#1801): the provider's own page in a
//! sandboxed frame on its own origin (`web/src/shell/blocks/embed.tsx`).
//! Only a URL a provider in `arugula_proto::embed::PROVIDERS` claims is
//! taken, and the frame loads that provider's embed form of it; anything
//! else is a browser block. The block keeps the URL and nothing of the
//! page: what the reader sees is Google's to say. Config `{url}`.
//!
//! Methods: `state`.

use std::sync::Arc;

use arugula_proto::block_wire::{Embed, EmbedCall, EmbedConfig, EmbedState};
use arugula_proto::embed::{Embeddable, embeddable};
use futures_util::future::BoxFuture;
use serde_json::Value;

use crate::block::{BlockCtx, Summary, TypedBlock};

pub struct EmbedBlock {
    ctx: BlockCtx,
    config: EmbedConfig,
    framed: Embeddable,
}

impl TypedBlock for EmbedBlock {
    type Wire = Embed;

    fn create(ctx: BlockCtx, config: EmbedConfig) -> Result<Arc<Self>, String> {
        // `check` passed it; the embed form is worked out here, since a
        // check can't change the config it's given.
        let framed = embeddable(&config.url)?;
        let b = Arc::new(EmbedBlock { ctx, config, framed });
        // Pages already connected hear of a new block's state only when it
        // changes: say it once.
        b.ctx.changed();
        Ok(b)
    }

    fn check(config: &EmbedConfig) -> Result<(), String> {
        embeddable(&config.url).map(drop)
    }

    fn config(&self) -> EmbedConfig {
        self.config.clone()
    }

    fn state(&self) -> EmbedState {
        let p = self.framed.provider.spec();
        EmbedState {
            url: self.framed.url.clone(),
            src: self.framed.src.clone(),
            provider: p.id,
            provider_name: p.name.to_owned(),
            domain: p.host.to_owned(),
        }
    }

    fn text(&self) -> String {
        let p = self.framed.provider.spec();
        format!(
            "{}: {}\n(The page is in a frame from {}: capture can't read inside it. Read it with {}'s own tools.)\n",
            p.name, self.framed.url, p.host, p.name
        )
    }

    fn call(&self, call: EmbedCall, _by: Option<&str>) -> BoxFuture<'static, Result<Value, String>> {
        match call {}
    }

    fn summary(&self) -> Summary {
        Summary { title: Some(self.framed.provider.spec().name.into()), ..Summary::default() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    fn cfg(v: Value) -> Result<EmbedConfig, String> {
        let c = serde_json::from_value::<EmbedConfig>(v).map_err(|e| e.to_string())?;
        EmbedBlock::check(&c).map(|()| c)
    }

    #[test]
    fn an_embed_is_a_google_doc_or_sheet_and_nothing_else() {
        let doc = "https://docs.google.com/document/d/1AbC_dEf-0123456789xyz/edit";
        assert_eq!(json!(cfg(json!({ "url": doc })).unwrap()), json!({ "url": doc }));
        assert!(
            cfg(json!({ "url": "https://docs.google.com/spreadsheets/d/1AbC_dEf-0123456789xyz/edit#gid=0" })).is_ok()
        );
        assert!(cfg(json!({})).is_err());
        for bad in ["https://example.com/", "http://docs.google.com/document/d/1AbC_dEf-0123456789xyz/edit"] {
            let e = cfg(json!({ "url": bad })).unwrap_err();
            assert!(e.contains("show kind port"), "{bad}: {e}");
        }
    }
}
