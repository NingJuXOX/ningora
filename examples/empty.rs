//! Size baseline for an App with no content. Build only for size measurements.
use ningora::prelude::*;

fn main() -> ningora::Result<()> {
    App::new("Empty", ())
        .view(|_| View::column())
        .update(|_, ()| {})
        .run()
}
