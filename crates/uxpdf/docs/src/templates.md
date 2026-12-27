# Templates

Each is one file of code and one of data, ready to be changed. A click on a page opens it in the playground.

```bash
uxpdf new my-project --template invoice
```

<div class="pages">

{{template invoice}}
{{template monthly_report}}
{{template letter}}
{{template ticket}}
{{template certificate}}
{{template resume}}

</div>

Their names are `invoice`, `monthly_report`, `letter`, `ticket`, `certificate` and `resume`. The code is in
[the repository](https://github.com/k18k/uxide/tree/main/crates/uxpdf/templates).
