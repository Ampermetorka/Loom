import LoomBridge
import LoomCore

extension CodeFieldLayer: LoomSecretHolder {
    var secretText: String { code }
    func submitSecretText() { invoke() }
}

extension LoomSecretField {
    func attach(_ input: LoomSecretInput, in owner: LoomView) {
        attach(input) { [weak owner, weak input] in owner?.focusSecret(input?.responder, in: input?.view) == true }
    }

    func attach(_ input: LoomFieldSecretInput, in owner: LoomView) {
        attach(input) { [weak owner, weak input] in owner?.focusSecret(input?.field, in: input?.field) == true }
    }

    func attach(_ field: CodeFieldLayer) {
        attach(field) { [weak field] in field?.view?.focusSecret(field?.responder, in: field?.view) == true }
    }
}

extension LoomView {
    public func bindSecretField(_ name: String, _ field: LoomSecretField) {
        let previous = secretFields.updateValue(field, forKey: name)
        for (id, control) in natives {
            guard let input = control as? LoomSecretInput, let e = renderer.controls[id], e.style.secretField == name else { continue }
            previous?.detach(input)
            field.attach(input, in: self)
        }
        for (id, input) in fallbackSecrets {
            guard let e = renderer.controls[id], e.style.secretField == name else { continue }
            previous?.detach(input)
            field.attach(input, in: self)
        }
        for (_, e) in renderer.controls where e.kind == .codeField && e.style.secretField == name {
            guard let cells = e.renderObject as? CodeFieldLayer else { continue }
            cells.view = self
            previous?.detach(cells)
            cells.configure(e, theme: renderer.theme)
        }
    }

    func attachSecretField(_ e: Element, _ control: LoomNativeControl) {
        let name = e.style.secretField
        guard !name.isEmpty, let input = control as? LoomSecretInput else { return }
        secretField(name).attach(input, in: self)
    }

    func attachFallbackSecret(_ e: Element, _ field: LoomSecretTextHost, id: ObjectIdentifier) {
        guard !e.style.secretField.isEmpty else { return }
        let input = LoomFieldSecretInput(field: field) { [weak self, weak e] text in
            guard let self, let e else { return }
            self.performSecretSubmit(e, text)
        }
        fallbackSecrets[id] = input
        secretField(e.style.secretField).attach(input, in: self)
    }

    func performSecretEdit(_ e: Element, _ value: Value) {
        LoomNativeControlChange.editSecret(value, of: e, in: runtime)
    }

    func performSecretSubmit(_ e: Element, _ text: String) {
        LoomNativeControlChange.submitSecret(text, of: e, in: runtime, field: secretFields[e.style.secretField])
    }

    fileprivate func focusSecret(_ target: LoomFocusTarget?, in host: LoomHost?) -> Bool {
        guard !isPassivePreview, let target, let window = host?.appKitView?.window else { return false }
        return window.focusTarget === target || window.makeFirstResponder(target)
    }

    @_spi(LoomTools) public func automationTypeSecret(_ input: String, into element: Element) -> Bool {
        guard automationVisible(element), !element.style.disabled, element.kind == .textField || element.kind == .codeField else { return false }
        let holder: LoomSecretHolder?
        if element.kind == .codeField {
            holder = element.renderObject as? CodeFieldLayer
        } else {
            holder = (materialize(element) as? LoomSecretInput) ?? fallbackSecrets[ObjectIdentifier(element)]
        }
        guard let holder else { return false }
        holder.setSecretText(holder.secretText + input)
        performSecretEdit(element, .string(holder.secretText))
        return true
    }
}

extension LoomMacPageView: LoomSecretFieldHost {
    package func secretField(_ name: String) -> LoomSecretField {
        if let bound = secretInputs[name] { return bound.field }
        let field = LoomSecretField()
        bindSecretField(name, field)
        return field
    }

    package func bindSecretField(_ name: String, _ field: LoomSecretField) {
        guard !name.isEmpty, secretInputs[name]?.field !== field else { return }
        secretInputs[name]?.field.follow(nil)
        secretInputs[name] = (field, LoomFieldSecretInput(read: { [weak self] in self?.typedSecret(name) ?? "" }, write: { [weak self] text in
            guard let self, session.handle?.observe([.string("secretField"), .string(name), .string(text)])?.firstFlag == true else { return }
            needsLayout = true
        }, submit: { [weak self] _ in
            guard let self, focusSecret(name) else { return }
            send([.int(11), .int(36), .null, .int(0)], editor: editing?.id)
        }))
        followSecretFields()
    }

    private func focusSecret(_ name: String) -> Bool {
        guard var found = session.handle?.observe([.string("fieldOrder"), .string(name), .bool(true)]), let id = found.integer(8),
              send([.int(16), .int(Int(truncatingIfNeeded: id)), .int(0)]) else { return false }
        return window?.makeFirstResponder(self) != false
    }

    private func typedSecret(_ name: String) -> String? {
        var reply = session.handle?.observe([.string("secretField"), .string(name)])
        return reply?.text()
    }

    func followSecretFields() {
        for (name, bound) in secretInputs {
            let hosted = slots.mounts.values.lazy.filter { $0.element.style.secretField == name }.compactMap { $0.element.renderObject as? LoomSecretInput }.first
            bound.field.follow(hosted ?? (typedSecret(name) == nil ? nil : bound.input)) { [weak self, weak hosted] in
                guard let self, let window else { return false }
                return hosted.map { window.makeFirstResponder($0.responder) } ?? focusSecret(name)
            }
        }
    }

    func tellSecrets(_ reply: LoomRustReader) {
        var reply = reply
        guard let flags = reply.byte(), flags & 32 != 0 else { return }
        if flags & 2 != 0 { _ = reply.text() }
        if flags & 4 != 0 { _ = (reply.count(), reply.text()) }
        if flags & 128 != 0 { _ = (reply.text(), reply.text()) }
        for _ in 0..<(reply.count() ?? 0) {
            guard reply.count() != nil, let kind = reply.byte(), let value = reply.value() else { return }
            if kind == 5, case let .record(told) = value, let name = told["name"]?.asString { secretInputs[name]?.field.onSubmit?(told["text"]?.asString ?? "") }
        }
    }
}
