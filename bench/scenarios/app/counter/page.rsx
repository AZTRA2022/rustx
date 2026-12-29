// Scenario 2, counter: the counter of bench/counter-rustx.
let mut n = 0;

fn Page() -> Element {
    return <div style={{ display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center", gap: "12px", height: "100vh" }}>
        <h1 style={{ fontSize: "20px", margin: "0" }}>Counter</h1>
        <p id="n" style={{ fontSize: "40px", margin: "0" }}>{n}</p>
        <button id="add" onClick={move |_| n += 1}>Add one</button>
    </div>;
}
