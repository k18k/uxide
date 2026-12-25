// For: UxideFormats
uxide.modules.UxideFormats = {
  // Making one takes long, and a list needs the same for every row.
  kept: {},
  keep(Kind, locale, options) {
    return (this.kept[Kind.name + locale + JSON.stringify(options)] ??= new Kind(locale, options));
  },
  write({ what: { kind, locale, value, places, currency, date, time, fields, unit } }) {
    const numbers = (options) => this.keep(Intl.NumberFormat, locale, options).format(value);
    const moment = (text, options) => this.keep(Intl.DateTimeFormat, locale, { timeZone: "UTC", ...options }).format(new Date(text));
    switch (kind) {
      case "percent": return numbers({ style: "percent" });
      case "currency": return numbers({ style: "currency", currency });
      // "Yesterday" and "now", but "1 week ago": the last week is another one.
      case "ago": return this.keep(Intl.RelativeTimeFormat, locale, { numeric: ["day", "second"].includes(unit) ? "auto" : "always" }).format(value, unit);
      case "compact":
        return numbers({ notation: "compact", ...(currency && { style: "currency", currency, maximumSignificantDigits: 3 }) });
      case "time": return moment(`1970-01-01T${time}Z`, { timeStyle: "short" });
      case "date": return moment(`${date}T00:00Z`, {
        short: { dateStyle: "short" },
        yMMMd: { year: "numeric", month: "short", day: "numeric" },
        yMMMMd: { dateStyle: "long" },
        yMMMMEEEEd: { dateStyle: "full" },
        MMMd: { month: "short", day: "numeric" },
        yMMMM: { year: "numeric", month: "long" },
        LLLL: { month: "long" },
        LLL: { month: "short" },
        cccc: { weekday: "long" },
        ccc: { weekday: "short" },
      }[fields]);
      default: return numbers(places === undefined ? {} : { minimumFractionDigits: places, maximumFractionDigits: places });
    }
  },
};
