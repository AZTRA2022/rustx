// Scenario 11, theme switch: 1 000 cards (3 000 elements); `#toggle` flips
// the class every card's colours depend on.
let mut dark = false;

fn Page() -> Element {
    return <div id="theme" className={if dark { "dark" } else { "light" }}>
        <button id="toggle" onClick={move |_| dark = !dark}>toggle</button>
        <div className="cards">
            {(0..1000).map(|i| <div key={i.to_string()} className="card"><b>{format!("card {i}")}</b><span>{format!("value {}", i * 7 % 100)}</span></div>).collect::<Vec<_>>()}
        </div>
    </div>;
}
