//! Synthetic index shape. All identifiers, labels and subjects are invented.
pub const INDEX: &str = r#"<!doctype html>
<html><head><title>Circulars</title></head><body>
<nav><a href="/circulars">Archive</a></nav>
<main><div class="grid-container usa-section">
<details><summary>Options</summary><pre><code>Example</code></pre></details>
<ol>
<li value="782"><a class="usa-link" data-discover="true" href="/circulars/782?page=1&amp;limit=5&amp;view=index">First &amp; second</a></li>
<li value="002"><a class="usa-link" data-discover="true" href="/circulars/002?page=1&amp;limit=5&amp;view=index">A correction</a></li>
<li value="51"><a class="usa-link" data-discover="true" href="/circulars/51?page=1&amp;limit=5&amp;view=index">Another observation</a></li>
<li value="913"><a class="usa-link" data-discover="true" href="/circulars/913?page=1&amp;limit=5&amp;view=index">A report</a></li>
<li value="118"><a class="usa-link" data-discover="true" href="/circulars/118?page=1&amp;limit=5&amp;view=index">Follow-up</a></li>
</ol>
<div class="display-flex flex-row flex-wrap"><div class="display-flex flex-fill">
<nav class="usa-pagination" aria-label="Pagination">
<ul class="usa-pagination__list">
<li><a class="usa-pagination__button usa-current" aria-label="Page 1" aria-current="true" data-discover="true" href="/circulars?limit=5&amp;view=index">1</a></li>
<li><a class="usa-pagination__button" aria-label="Page 2" aria-current="false" data-discover="true" href="/circulars?page=2&amp;limit=5&amp;view=index">2</a></li>
<li><a class="usa-pagination__button" aria-label="Page 3" aria-current="false" data-discover="true" href="/circulars?page=3&amp;limit=5&amp;view=index">3</a></li>
</ul>
</nav></div></div></div></main></body></html>"#;
