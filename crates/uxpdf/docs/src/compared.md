# Compared with others

The most used ways to make a PDF fall into three groups. This is what uxpdf has of each, as of December 2026.

**Browsers and HTML**: Puppeteer, Playwright, wkhtmltopdf, WeasyPrint. They print web pages. If you already have the page, that
is the shortest way. A browser is a large program to install and to start, and tables and page numbers are hard to
control. uxpdf does not read HTML or CSS.

**Drawing**: PDFKit, jsPDF, pdf-lib, fpdf2, printpdf. You say where each line goes. uxpdf does that for you.

**Layout**: react-pdf, pdfmake, ReportLab, QuestPDF, Typst. You describe the document, as here.

| What they can do | uxpdf |
|---|---|
| Flow over pages, page numbers, headers and footers | Yes |
| Tables: repeated heading, widths, cells over columns and rows | Yes |
| Styles in a text, lists, columns, links, bookmarks, contents | Yes |
| Themes for a whole document | Yes |
| JPEG, PNG with transparency, SVG | Yes; gradients in an SVG show as one color |
| QR codes and bar codes | Yes; bar codes of the kind Code 128 |
| Charts | Bars and lines; others as SVG |
| Fonts of your own, with kerning | Yes |
| Watermarks, turned and see-through elements | Yes |
| Passwords and rights | Yes, AES-256 |
| PDF/A, PDF/UA, tagged files, attached files, Factur-X | Yes: PDF/A-3b and PDF/UA-1 |
| Fields to fill in | Texts and boxes to tick |
| Runs in browsers, in Node and as a command | Yes |
| HTML and CSS | No |
| Reading, joining or changing PDF files that exist | No: use `lopdf`, `qpdf` or pdf-lib |
| Arabic, Hebrew, Hindi and other scripts with their own rules | No |
| Signatures, footnotes, formulas, hyphenation by itself | No |

If one of the last four lines is what you need, one of the others is the better choice today. If something else is missing,
[tell us](https://github.com/k18k/uxide/issues).
