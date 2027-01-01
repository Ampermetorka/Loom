use super::{guard, lend_short};
use crate::{
    FAILED_ANSWER, LoomBridgeAnswer, REFUSED_ANSWER,
    prelude_cache::{self, LoomPreludeCacheOpening},
};

control_calls! {
    fn loom_prelude_cache_open(
        previous: u64,
        request: *const u8,
        length: usize,
        own_key: *const u8,
        own_length: usize,
        bundled_key: *const u8,
        bundled_length: usize
    ) -> LoomPreludeCacheOpening =
        LoomPreludeCacheOpening::without_cache(FAILED_ANSWER),
        lend_short(request, length, |request| {
            lend_short(own_key, own_length, |own_key| {
                lend_short(bundled_key, bundled_length, |bundled_key| {
                    let (Some(request), Some(own_key), Some(bundled_key)) =
                        (request, own_key, bundled_key)
                    else {
                        return LoomPreludeCacheOpening::without_cache(REFUSED_ANSWER);
                    };
                    prelude_cache::open(previous, request, own_key, bundled_key)
                })
            })
        });

    fn loom_prelude_cache_store(
        cache: u64,
        request: *const u8,
        length: usize,
        document: *const u8,
        document_length: usize
    ) -> LoomBridgeAnswer = FAILED_ANSWER,
        lend_short(request, length, |request| {
            lend_short(document, document_length, |document| {
                let (Some(request), Some(document)) = (request, document) else {
                    return REFUSED_ANSWER;
                };
                prelude_cache::store(cache, request, document)
            })
        });
}
