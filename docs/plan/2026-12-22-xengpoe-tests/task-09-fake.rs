impl FakeHttp {
    /// Every connection the worker opens leads to this same site.
    pub fn connect(&self) -> worker::Connect {
        let http = self.clone();
        Arc::new(move || Box::new(http.clone()))
    }
}
