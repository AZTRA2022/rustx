// 100 000 rows through `rustx::virtual_list`: only the rows in the 600 px
// box and 8 more each side are mounted. `scroll <n>` in a headless script
// times a wheel notch (Blitz scrolls, `onScroll` moves the rows).
fn Page() -> Element {
    return <div id="list">
        {rustx::virtual_list(100_000, 24.0, 600.0, |i| <div key={i.to_string()} className="row">{format!("row {i}")}</div>)}
    </div>;
}
