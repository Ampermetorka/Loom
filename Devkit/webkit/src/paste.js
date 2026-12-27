(text => {
    let page = document, field = page.activeElement;
    for (let inner; (inner = field?.shadowRoot ?? field?.contentDocument)?.activeElement; field = inner.activeElement) page = field.contentDocument ?? page;
    if (field?.contentWindow) return false;
    const view = page.defaultView, clipboardData = new view.DataTransfer();
    clipboardData.setData("text/plain", text);
    const event = new view.ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true, composed: true });
    if ((field ?? page).dispatchEvent(event)) page.execCommand("insertText", false, text);
    return true;
})(TEXT)
