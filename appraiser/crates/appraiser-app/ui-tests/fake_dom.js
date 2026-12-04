// A minimal DOM stand-in for mount.js (no package). Setting innerHTML-like properties throws.
class FakeNode {
  constructor(doc) {
    this.doc = doc;
    this.children = [];
    this.parent = null;
  }
  appendChild(c) {
    c.parent = this;
    this.children.push(c);
    return c;
  }
  replaceChildren(...cs) {
    this.children = [];
    for (const c of cs) this.appendChild(c);
  }
  get textContent() {
    return this.children.map((c) => c.textContent).join("");
  }
}

class FakeText extends FakeNode {
  constructor(doc, text) {
    super(doc);
    this.data = String(text);
  }
  get textContent() {
    return this.data;
  }
}

class FakeElement extends FakeNode {
  constructor(doc, tag) {
    super(doc);
    this.tagName = tag;
    this.attrs = {};
    this.listeners = {};
    this.className = "";
    this.checked = false;
    this.value = "";
    this.disabled = false;
    const props = {};
    this.style = {
      props,
      setProperty(k, v) {
        props[k] = String(v);
      },
    };
  }
  setAttribute(k, v) {
    if (/^on/i.test(k)) throw new Error(`event attribute ${k}`);
    this.attrs[k] = String(v);
  }
  addEventListener(ev, f) {
    (this.listeners[ev] ||= []).push(f);
  }
  dispatch(ev, extra = {}) {
    for (const f of this.listeners[ev] || []) f({ target: this, preventDefault() {}, ...extra });
  }
  dispatchEvent(ev) {
    this.dispatch(ev.type);
    return true;
  }
  focus() {
    this.doc.activeElement = this;
  }
  set textContent(t) {
    this.children = [];
    this.appendChild(this.doc.createTextNode(t));
  }
  get textContent() {
    return super.textContent;
  }
}
for (const bad of ["innerHTML", "outerHTML"]) {
  Object.defineProperty(FakeElement.prototype, bad, {
    set() {
      throw new Error(`${bad} used`);
    },
  });
}
FakeElement.prototype.insertAdjacentHTML = () => {
  throw new Error("insertAdjacentHTML used");
};

export class FakeDocument {
  constructor() {
    this.elements = [];
    this.textNodes = [];
    this.activeElement = null;
  }
  createElement(tag) {
    const e = new FakeElement(this, tag);
    this.elements.push(e);
    return e;
  }
  createTextNode(t) {
    this.textNodes.push(String(t));
    return new FakeText(this, t);
  }
  write() {
    throw new Error("document.write used");
  }
}
