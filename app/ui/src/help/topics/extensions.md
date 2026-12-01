# Extensions

Adds analyses written by others (or by you) as R code with a dialog of their own, run through the same bridge as **Tools › Run R Code** and marked as computed outside PrismStatistics.

## When to use it
- For a method an extension provides that PrismStatistics doesn't have.
- To give students or colleagues a dialog for an R analysis instead of the code.

## How to use it
Choose **Tools › Extensions**. The list shows every extension: its name and version, what it does, the R packages it needs, and whether it is **Reviewed** or **Not reviewed**. **Open…** shows its dialog: put variables in its boxes, set its options, and run. **Install from a file…** adds an extension (a `.prismext` file); it stays installed for later sessions. **Remove** takes out one you installed.

## Reviewed and not reviewed
PrismStatistics carries a catalog of extensions the maintainer has read and tested, each with the SHA-256 checksum of its file. An extension is **Reviewed** only when its file matches a catalog entry exactly; a file changed by even one character, or one not in the catalog, is **Not reviewed**, and its results say so in their title. Read the code of an extension that isn't reviewed before running it: it runs in R with your permissions.

## What you get
A result titled with the extension's name, marked "computed outside PrismStatistics", with everything R printed and the tables the extension hands back. The record keeps the code the extension made from your choices, with the extension's name, version and checksum, so **Run again** repeats it and the R script export includes it. As with any R code, opening a project never runs it by itself.

## Writing one
An extension is a JSON file: `format` ("PrismStatistics extension"), `format_version` (1), an `id`, `name`, `version`, `author`, `license`, `description`, the R `packages` it needs, `roles` (each with a `key`, `label`, `kind` "one" or "many", and `accepts` "numeric" or "any"), `options` (each with a `key`, `label`, `type` "number", "text", "toggle" or "choice", a `default` and, for a choice, its `choices`), and `code`: R code in which `{{key}}` stands for a role's variable name (as an R string, or a vector of them) or an option's value. The data are in `d`; hand tables back with `prism_table(x, "title")`. Values are always written into the code as R literals, never as code. The two reviewed extensions that come with PrismStatistics are examples.
