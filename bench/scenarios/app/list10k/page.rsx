// Scenario 4, 10000 elements: 10000 keyed rows. `#bump` changes the first
// row's text, so a click is one update in a list of 10000.
let mut first = 0;

fn Page() -> Element {
    return <div>
        <button id="bump" onClick={move |_| first += 1}>bump</button>
        <div id="rows">
            {(0..10000).map(|i| <div key={i.to_string()} className="row">{if i == 0 { format!("row 0 bumped {first}") } else { format!("row {i}") }}</div>).collect::<Vec<_>>()}
        </div>
    </div>;
}
