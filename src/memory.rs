//! Devolve ao sistema a memória que o glibc já liberou mas guarda nas arenas.

#[cfg(all(target_os = "linux", target_env = "gnu"))]
extern "C" {
    fn malloc_trim(pad: usize) -> i32;
}

/// Pede ao glibc para devolver páginas livres das arenas. Chamar depois de
/// fechar janelas pesadas, como a pré-visualização e a configuração.
pub fn release_free_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    // SAFETY: malloc_trim só mexe nas estruturas internas do alocador do glibc.
    unsafe {
        malloc_trim(0);
    }
}
