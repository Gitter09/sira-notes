import AppKit

@MainActor
final class VimKeys {
    private enum Mode: String { case normal = "Normal", insert = "Insert", visual = "Visual" }
    private struct Register {
        let text: NSAttributedString
        let linewise: Bool
    }

    private var state = Mode.normal
    private var count = 0
    private var operatorCount = 1
    private var pending: Character?
    private var anchor = 0
    private var head = 0
    private var visualRange: NSRange?
    private var column: Int?
    private var register: Register?

    var mode: String { state.rawValue }

    func reset() {
        state = .normal
        clearSequence()
        column = nil
        visualRange = nil
    }

    func handle(_ event: NSEvent, in view: NSTextView) -> Bool {
        let modifiers = event.modifierFlags.intersection([.command, .option, .control, .shift])
        guard !view.hasMarkedText(), !modifiers.contains(.command), !modifiers.contains(.option) else {
            clearSequence()
            return false
        }
        let text = view.string as NSString
        let selection = view.selectedRange()
        let caret = boundary(selection.location, in: text)
        if event.keyCode == 53, modifiers.isEmpty {
            let target: Int
            switch state {
            case .insert: target = max(line(at: caret, in: text).start, previous(caret, in: text))
            case .visual: target = visualRange == selection ? head : caret
            case .normal: target = caret
            }
            reset()
            select(normal(target, in: text), in: view)
            return true
        }
        guard state != .insert else { return false }
        if modifiers == .control, event.charactersIgnoringModifiers == "r" {
            let times = max(count, 1)
            reset()
            for _ in 0..<times {
                guard let undo = view.undoManager, undo.canRedo else { break }
                undo.redo()
            }
            return true
        }
        guard !modifiers.contains(.control), let characters = event.characters,
              characters.count == 1, let key = characters.first, key.isASCII,
              let ascii = key.asciiValue, (32...126).contains(ascii) else {
            clearSequence()
            return false
        }
        if (49...57).contains(ascii) || (key == "0" && count != 0) {
            count = min(count * 10 + Int(ascii - 48), 999_999)
            return true
        }
        if state == .visual, visualRange != selection {
            anchor = caret
            head = normal(selection.length == 0 ? caret : previous(NSMaxRange(selection), in: text), in: text)
        }
        let position = state == .visual ? head : normal(caret, in: text)
        let times = max(count, 1)
        let numbered = count > 0

        if let command = pending {
            let repetitions = min(operatorCount * times, 999_999)
            clearSequence()
            column = nil
            if command == "g", key == "g" {
                move(to: firstNonblank(lineNumber(repetitions, in: text), in: text), text: text, view: view)
            } else if command == "d" || command == "y" {
                if key == command {
                    lineOperation(command, at: position, times: repetitions, text: text, view: view)
                } else if command == "d", key == "w" {
                    let end = wordMotion("w", from: position, times: repetitions, in: text)
                    let last = line(at: end, in: text)
                    let stop = last.start > position && firstNonblank(last.start, in: text) == end
                        ? line(at: previous(last.start, in: text), in: text).end : end
                    operate(command, range: span(position, max(position, stop)), in: view)
                }
            }
            return true
        }
        count = 0
        if key != "j", key != "k" { column = nil }
        if key == "g" || (state == .normal && (key == "d" || key == "y")) {
            pending = key
            operatorCount = times
            return true
        }

        let row = line(at: position, in: text)
        switch key {
        case "h", "l":
            var target = position
            for _ in 0..<times {
                let step = key == "h" ? previous(target, in: text) : next(target, in: text)
                guard step != target, step >= row.start, step < row.end else { break }
                target = step
            }
            move(to: target, text: text, view: view)
        case "j", "k":
            if column == nil {
                var offset = row.start
                var index = 0
                while offset < position { offset = next(offset, in: text); index += 1 }
                column = index
            }
            var target = row.start
            for _ in 0..<times {
                let current = line(at: target, in: text)
                if key == "j" {
                    guard current.next > current.end else { break }
                    target = current.next
                } else {
                    guard target > 0 else { break }
                    target = line(at: previous(target, in: text), in: text).start
                }
            }
            let end = line(at: target, in: text).end
            for _ in 0..<(column ?? 0) {
                let step = next(target, in: text)
                guard step < end else { break }
                target = step
            }
            move(to: target, text: text, view: view)
        case "w", "b", "e": move(to: wordMotion(key, from: position, times: times, in: text), text: text, view: view)
        case "0": move(to: row.start, text: text, view: view)
        case "$":
            var end = row
            for _ in 1..<times {
                guard end.next > end.end else { break }
                end = line(at: end.next, in: text)
            }
            move(to: end.end, text: text, view: view)
        case "G":
            let target = numbered ? lineNumber(times, in: text) : text.length
            move(to: firstNonblank(target, in: text), text: text, view: view)
        case "v":
            if state == .visual {
                reset()
                select(position, in: view)
            } else {
                state = .visual
                anchor = position
                move(to: position, text: text, view: view)
            }
        case "d" where state == .visual, "y" where state == .visual, "x" where state == .visual:
            let range = selectionBetween(anchor, position, in: text)
            reset()
            operate(key == "y" ? "y" : "d", range: range, in: view)
        case "i", "a", "o", "A", "I":
            guard state == .normal else { return true }
            var target = position
            switch key {
            case "a": target = min(next(position, in: text), row.end)
            case "A": target = row.end
            case "I": target = firstNonblank(position, in: text)
            case "o":
                target = row.next > row.end ? row.next : row.end
                let separator = row.next > row.end
                    ? text.substring(with: span(row.end, row.next)) : "\n"
                view.breakUndoCoalescing()
                view.insertText(separator, replacementRange: span(target, target))
                if row.next == row.end { target = view.selectedRange().location }
            default: break
            }
            state = .insert
            select(target, in: view)
        case "x":
            var end = position
            for _ in 0..<times {
                guard end < row.end else { break }
                end = next(end, in: text)
            }
            operate("d", range: span(position, end), in: view)
        case "p" where state == .normal:
            put(at: position, times: times, in: view, text: text)
        case "u" where state == .normal:
            for _ in 0..<times {
                guard let undo = view.undoManager, undo.canUndo else { break }
                undo.undo()
            }
        default: break
        }
        return true
    }

    private func clearSequence() {
        count = 0
        operatorCount = 1
        pending = nil
    }

    private func select(_ position: Int, in view: NSTextView) {
        let range = span(position, position)
        view.setSelectedRange(range)
        view.scrollRangeToVisible(range)
    }

    private func move(to target: Int, text: NSString, view: NSTextView) {
        let position = normal(target, in: text)
        guard state == .visual else { select(position, in: view); return }
        head = position
        let range = selectionBetween(anchor, head, in: text)
        visualRange = range
        view.setSelectedRange(range)
        view.scrollRangeToVisible(span(head, head))
    }

    private func selectionBetween(_ first: Int, _ second: Int, in text: NSString) -> NSRange {
        span(min(first, second), next(max(first, second), in: text))
    }

    private func operate(_ command: Character, range: NSRange, deletion: NSRange? = nil,
                         linewise: Bool = false, in view: NSTextView) {
        guard let storage = view.textStorage, range.length > 0 || linewise else { return }
        let copy = NSMutableAttributedString(attributedString: storage.attributedSubstring(from: range))
        if linewise, copy.string.last?.isNewline != true {
            copy.append(NSAttributedString(string: "\n", attributes: view.typingAttributes))
        }
        register = Register(text: copy, linewise: linewise)
        let target = deletion ?? range
        if command == "d", target.length > 0 {
            view.breakUndoCoalescing()
            view.setSelectedRange(target)
            view.deleteBackward(nil)
            view.breakUndoCoalescing()
        }
        select(normal(command == "d" ? target.location : range.location, in: view.string as NSString), in: view)
    }

    private func lineOperation(_ command: Character, at position: Int, times: Int,
                               text: NSString, view: NSTextView) {
        var row = line(at: position, in: text)
        let start = row.start
        for _ in 1..<times {
            guard row.next > row.end else { break }
            row = line(at: row.next, in: text)
        }
        let deletionStart = row.next == row.end && start > 0 ? previous(start, in: text) : start
        operate(command, range: span(start, row.next), deletion: span(deletionStart, row.next),
                linewise: true, in: view)
    }

    private func put(at position: Int, times: Int, in view: NSTextView, text: NSString) {
        guard let register else { return }
        let row = line(at: position, in: text)
        let target = register.linewise ? row.next : min(next(position, in: text), row.end)
        let insertion = NSMutableAttributedString(string: "")
        let needsSeparator = register.linewise && row.next == row.end && text.length > 0
        if needsSeparator {
            insertion.append(NSAttributedString(string: "\n", attributes: view.typingAttributes))
        }
        let content = target + insertion.length
        for _ in 0..<times { insertion.append(register.text) }
        if needsSeparator {
            let string = insertion.string as NSString
            insertion.deleteCharacters(in: span(previous(string.length, in: string), string.length))
        }
        view.breakUndoCoalescing()
        view.insertText(insertion, replacementRange: span(target, target))
        view.breakUndoCoalescing()
        let updated = view.string as NSString
        let end = view.selectedRange().location
        if end > target {
            select(register.linewise ? firstNonblank(content, in: updated)
                   : normal(previous(end, in: updated), in: updated), in: view)
        }
    }

    private func wordMotion(_ key: Character, from start: Int, times: Int, in text: NSString) -> Int {
        func kind(_ offset: Int) -> Int {
            guard offset < text.length else { return 0 }
            let grapheme = text.substring(with: span(offset, next(offset, in: text))).first
            if grapheme?.isWhitespace == true { return 0 }
            if grapheme?.isLetter == true || grapheme?.isNumber == true || grapheme == "_" { return 1 }
            return 2
        }
        var cursor = start
        for _ in 0..<times {
            let initial = cursor
            if key == "b" {
                cursor = previous(cursor, in: text)
                while cursor > 0, kind(cursor) == 0 { cursor = previous(cursor, in: text) }
                let category = kind(cursor)
                while cursor > 0 {
                    let prior = previous(cursor, in: text)
                    guard kind(prior) == category else { break }
                    cursor = prior
                }
            } else if key == "w" {
                let category = kind(cursor)
                while cursor < text.length, kind(cursor) == category { cursor = next(cursor, in: text) }
                while cursor < text.length, kind(cursor) == 0 { cursor = next(cursor, in: text) }
            } else if cursor < text.length {
                cursor = next(cursor, in: text)
                while cursor < text.length, kind(cursor) == 0 { cursor = next(cursor, in: text) }
                let category = kind(cursor)
                while cursor < text.length {
                    let following = next(cursor, in: text)
                    guard following < text.length, kind(following) == category else { break }
                    cursor = following
                }
            }
            if cursor == initial { break }
        }
        return cursor
    }

    private func line(at offset: Int, in text: NSString) -> (start: Int, end: Int, next: Int) {
        if text.length == 0 { return (0, 0, 0) }
        let offset = min(offset, text.length)
        var start = 0, end = 0, following = 0
        text.getLineStart(&start, end: &following, contentsEnd: &end,
                          for: NSRange(location: min(offset, text.length - 1), length: 0))
        if offset == text.length, following > end { return (offset, offset, offset) }
        return (start, end, following)
    }

    private func lineNumber(_ number: Int, in text: NSString) -> Int {
        var offset = 0
        for _ in 1..<number {
            let row = line(at: offset, in: text)
            guard row.next > row.end else { break }
            offset = row.next
        }
        return offset
    }

    private func firstNonblank(_ position: Int, in text: NSString) -> Int {
        let row = line(at: position, in: text)
        var offset = row.start
        while offset < row.end, let scalar = Unicode.Scalar(text.character(at: offset)),
              CharacterSet.whitespaces.contains(scalar) {
            offset = next(offset, in: text)
        }
        return offset
    }

    private func normal(_ position: Int, in text: NSString) -> Int {
        let offset = boundary(position, in: text)
        let row = line(at: offset, in: text)
        return row.end > row.start && offset >= row.end ? previous(row.end, in: text) : offset
    }

    private func boundary(_ offset: Int, in text: NSString) -> Int {
        offset < text.length ? text.rangeOfComposedCharacterSequence(at: offset).location : text.length
    }

    private func previous(_ offset: Int, in text: NSString) -> Int {
        offset > 0 ? text.rangeOfComposedCharacterSequence(at: min(offset, text.length) - 1).location : 0
    }

    private func next(_ offset: Int, in text: NSString) -> Int {
        offset < text.length ? NSMaxRange(text.rangeOfComposedCharacterSequence(at: offset)) : text.length
    }

    private func span(_ start: Int, _ end: Int) -> NSRange {
        NSRange(location: start, length: end - start)
    }
}
