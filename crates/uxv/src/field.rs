use std::fmt;
use std::marker::PhantomData;

/// The name of a field of `T`. `#[derive(Uxv)]` makes one for each, in capital letters, so that a slip does not
/// compile:
///
/// ```
/// use uxv::Uxv;
///
/// #[derive(Uxv)]
/// struct SignUp {
///     #[uxv(email, rename = "mail")]
///     email: String,
/// }
///
/// assert_eq!(SignUp::EMAIL.name(), "mail");
/// let errors = SignUp::from_json(r#"{ "mail": "ada" }"#).err().unwrap();
/// assert_eq!(errors.of(SignUp::EMAIL.name()).count(), 1);
/// ```
pub struct Field<T> {
    name: &'static str,
    of: PhantomData<fn() -> T>,
}

impl<T> Field<T> {
    #[doc(hidden)]
    pub const fn new(name: &'static str) -> Self {
        Field { name, of: PhantomData }
    }

    /// Its name in JSON.
    pub const fn name(self) -> &'static str {
        self.name
    }
}

impl<T> Clone for Field<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Field<T> {}

impl<T> PartialEq for Field<T> {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl<T> Eq for Field<T> {}

impl<T> fmt::Debug for Field<T> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name)
    }
}
