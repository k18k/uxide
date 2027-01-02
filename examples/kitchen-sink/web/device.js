// What the report says about the device, and where the page is.
uxide.modules.Device = {
  about: () => navigator.userAgent,
  origin: () => location.origin,
};
