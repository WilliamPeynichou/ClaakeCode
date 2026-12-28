/**
 * Puts a drawing in place of the one that is there. The elements that are in both stay the same ones: the focus, the text
 * that is being written, the scroll and the animations go on. They match with the same tag, id and class: what changes in an
 * element goes in its other attributes.
 */
export function putInPlace(here: Element, html: string): void {
  const next = document.createElement("template");
  next.innerHTML = html;
  morphChildren(here, next.content);
  here.querySelectorAll<Field>("input, textarea, select").forEach(showDrawnValue);
}

function morphChildren(now: ParentNode & Node, next: ParentNode & Node): void {
  const left = [...now.childNodes];
  const pairs = [...next.childNodes].map((drawn): [Node, Node] => {
    const at = left.findIndex((node) => alike(node, drawn));
    return [at < 0 ? drawn : left.splice(at, 1)[0], drawn];
  });
  for (const node of left) {
    // A dialog gives the focus back when it closes.
    if (node instanceof HTMLDialogElement) node.close();
    node.remove();
  }
  pairs.forEach(([node, drawn], place) => {
    if (now.childNodes[place] !== node) now.insertBefore(node, now.childNodes[place] ?? null);
    if (node === drawn) focusIn(node);
    else if (node instanceof Element) morph(node, drawn as Element);
    else if (node.nodeValue !== drawn.nodeValue) node.nodeValue = drawn.nodeValue;
  });
}

const alike = (a: Node, b: Node) => a.nodeName === b.nodeName && nameOf(a) === nameOf(b);
const nameOf = (node: Node) => (node instanceof Element ? `${node.id} ${node.getAttribute("class")}` : "");

function morph(now: Element, next: Element): void {
  if (now.isEqualNode(next)) return;
  for (const { name } of [...now.attributes]) {
    // The window opens the dialogs itself.
    if (!next.hasAttribute(name) && !(name === "open" && now instanceof HTMLDialogElement)) now.removeAttribute(name);
  }
  for (const { name, value } of [...next.attributes]) if (now.getAttribute(name) !== value) now.setAttribute(name, value);
  morphChildren(now, next);
}

function focusIn(node: Node): void {
  if (!(node instanceof Element)) return;
  const first = node.matches("[autofocus]") ? node : node.querySelector("[autofocus]");
  (first as HTMLElement | null)?.focus();
}

type Field = HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement;

/** The user may have changed the field since: only the one where he writes now keeps his words. */
function showDrawnValue(field: Field): void {
  const isList = field instanceof HTMLSelectElement;
  if (field === document.activeElement && !isList) return;
  const drawn = isList ? [...field.options].find((option) => option.defaultSelected)?.value : field.defaultValue;
  if (drawn !== undefined && field.value !== drawn) field.value = drawn;
}
