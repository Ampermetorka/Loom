// What the Swift targets around the highlighter hold and that is not built here: the syntax kinds of CodeTyping.
// The Lexer, LoomSyntax.tokens and tokenPages (from Sources/LoomCompiler) and CodeHighlight are compiled from the repository.
enum CodeTyping {
    enum Syntax { case plain, loom, json }
}
