// Scenario 9, large text: 2 000 paragraphs of about 300 characters.
// `#bump` changes the first paragraph, so a click is one text update.
let mut first = 0;

fn Page() -> Element {
    return <div id="text">
        <button id="bump" onClick={move |_| first += 1}>bump</button>
        {(0..2000).map(|i| <p key={i.to_string()}>{format!("{i} {} Lorem ipsum dolor sit amet, consectetur adipiscing elit, sed do eiusmod tempor incididunt ut labore et dolore magna aliqua. Ut enim ad minim veniam, quis nostrud exercitation ullamco laboris nisi ut aliquip ex ea commodo consequat. Duis aute irure dolor in reprehenderit in voluptate velit esse cillum dolore.", if i == 0 { first } else { 0 })}</p>).collect::<Vec<_>>()}
    </div>;
}
