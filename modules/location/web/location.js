// For: UxideLocation
{
  const options = (accuracy) => ({ enableHighAccuracy: accuracy === "Exact", timeout: 20000, maximumAge: accuracy === "City" ? 600000 : 0 });
  const plain = ({ coords, timestamp }) => ({
    latitude: coords.latitude,
    longitude: coords.longitude,
    accuracy: coords.accuracy,
    altitude: coords.altitude,
    speed: coords.speed,
    heading: Number.isNaN(coords.heading) ? null : coords.heading,
    timestamp,
  });

  uxide.modules.UxideLocation = {
    current: ({ accuracy }) => new Promise((done, fail) => {
      // Only pages with https, and localhost, have it.
      if (!navigator.geolocation) throw new Error("This page cannot see the location");
      navigator.geolocation.getCurrentPosition((place) => done(plain(place)), ({ code, message }) =>
        fail(new Error(code === 1 ? "The app may not see the location" : `The location is not known: ${message}`)), options(accuracy));
    }),
    follow({ accuracy }, call) {
      const id = navigator.geolocation?.watchPosition((place) => call.reply(plain(place)), () => {}, options(accuracy));
      call.onCancel(() => navigator.geolocation?.clearWatch(id));
    },
  };
}
