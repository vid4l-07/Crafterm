use super::Data;
use serde::{Deserialize, Serialize};

pub const BAG: usize = 27;
pub const ARMOR: usize = 2;
const CHEST_START: usize = BAG + ARMOR;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub id: String,
    pub count: u16,
    /// Usos restantes. Cero para materiales sin desgaste.
    pub wear: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inventory {
    pub slots: Vec<Option<Stack>>,
}

impl Default for Inventory {
    fn default() -> Self {
        Self {
            slots: vec![None; BAG + ARMOR],
        }
    }
}

impl Inventory {
    pub fn chest() -> Self {
        Self {
            slots: vec![None; BAG],
        }
    }

    /// La armadura equipada queda fuera de las operaciones automáticas.
    pub fn count(&self, id: &str) -> u16 {
        self.slots
            .iter()
            .take(BAG)
            .flatten()
            .filter(|s| s.id == id)
            .fold(0, |total, stack| total.saturating_add(stack.count))
    }

    /// Comprueba el espacio antes de modificar nada. Completa las pilas
    /// empezadas antes de ocupar huecos nuevos en la barra rápida.
    pub fn add(&mut self, data: &Data, mut stack: Stack) -> Result<(), String> {
        let item = data.items.get(&stack.id).ok_or("Objeto desconocido")?;
        if stack.count == 0
            || stack.wear > item.durability
            || (item.durability > 0 && stack.wear == 0)
        {
            return Err("Pila incorrecta".into());
        }
        let capacity = self
            .slots
            .iter()
            .take(BAG)
            .map(|slot| match slot {
                None => item.stack,
                Some(s) if s.id == stack.id => item.stack.saturating_sub(s.count),
                _ => 0,
            })
            .fold(0, u16::saturating_add);
        if capacity < stack.count {
            return Err("Inventario lleno".into());
        }

        for s in self
            .slots
            .iter_mut()
            .take(BAG)
            .flatten()
            .filter(|s| s.id == stack.id)
        {
            let n = stack.count.min(item.stack.saturating_sub(s.count));
            s.count += n;
            stack.count -= n;
            if stack.count == 0 {
                return Ok(());
            }
        }
        for slot in self.slots.iter_mut().take(BAG).filter(|s| s.is_none()) {
            let count = stack.count.min(item.stack);
            *slot = Some(Stack {
                count,
                ..stack.clone()
            });
            stack.count -= count;
            if stack.count == 0 {
                break;
            }
        }
        Ok(())
    }

    /// n = 0 extrae la pila completa.
    pub fn take(&mut self, index: usize, n: u16) -> Result<Stack, String> {
        let slot = self.slots.get_mut(index).ok_or("Índice inválido")?;
        let stack = slot.as_mut().ok_or("Hueco vacío")?;
        if n > stack.count {
            return Err("Cantidad insuficiente".into());
        }
        if n == 0 || n == stack.count {
            return slot.take().ok_or_else(|| "Hueco vacío".into());
        }
        stack.count -= n;
        Ok(Stack {
            count: n,
            ..stack.clone()
        })
    }

    pub fn remove(&mut self, id: &str, mut n: u16) -> Result<(), String> {
        if n == 0 || self.count(id) < n {
            return Err(format!("Falta {id}"));
        }
        for slot in self.slots.iter_mut().take(BAG) {
            if let Some(stack) = slot
                && stack.id == id
            {
                let taken = n.min(stack.count);
                stack.count -= taken;
                n -= taken;
                if stack.count == 0 {
                    *slot = None;
                }
                if n == 0 {
                    break;
                }
            }
        }
        Ok(())
    }

    /// El protocolo numera primero la mochila, después el equipo y al final
    /// el cofre. El servidor solo entrega el cofre cuando está al alcance.
    pub fn transfer(
        &mut self,
        data: &Data,
        chest: Option<&mut Inventory>,
        from: usize,
        to: usize,
        n: u16,
    ) -> Result<(), String> {
        if from == to || self.slots.len() != CHEST_START || from.max(to) >= CHEST_START + BAG {
            return Err("Índice inválido".into());
        }
        let mut slots = self
            .slots
            .iter_mut()
            .chain(chest.into_iter().flat_map(|c| &mut c.slots));
        let first = slots.nth(from.min(to)).ok_or("Cofre cerrado")?;
        let second = slots.nth(from.abs_diff(to) - 1).ok_or("Cofre cerrado")?;
        let (src, dst) = if from < to {
            (first, second)
        } else {
            (second, first)
        };

        let accepts = |index: usize, stack: &Stack| {
            !(BAG..CHEST_START).contains(&index)
                || data
                    .items
                    .get(&stack.id)
                    .is_some_and(|item| item.equip == Some(index - BAG))
        };
        let stack = src.as_mut().ok_or("Hueco vacío")?;
        let limit = data.items.get(&stack.id).ok_or("Objeto desconocido")?.stack;
        if !accepts(to, stack) || n > stack.count {
            return Err("Movimiento inválido".into());
        }
        let quantity = if n == 0 { stack.count } else { n };
        match dst {
            Some(other) if other.id != stack.id => {
                if quantity != stack.count || !accepts(from, other) {
                    return Err("Intercambio incompatible".into());
                }
                std::mem::swap(src, dst);
                return Ok(());
            }
            Some(other) => {
                let room = limit.saturating_sub(other.count);
                if room == 0 || n > room {
                    return Err("La pila no tiene espacio".into());
                }
                let moved = quantity.min(room);
                other.count += moved;
                stack.count -= moved;
            }
            None => {
                *dst = Some(Stack {
                    count: quantity,
                    ..stack.clone()
                });
                stack.count -= quantity;
            }
        }
        if stack.count == 0 {
            *src = None;
        }
        Ok(())
    }

    /// Simula el pago en una copia. Así también se contemplan ingredientes
    /// repetidos y huecos liberados por la propia receta.
    fn prepare(
        &self,
        data: &Data,
        index: usize,
        stations: &[String],
    ) -> Result<(Self, Stack), String> {
        let recipe = data.recipes.get(index).ok_or("Receta inexistente")?;
        if let Some(id) = &recipe.station
            && !stations.contains(id)
        {
            return Err(format!("Requiere {}", data.blocks[id].name));
        }
        let mut next = self.clone();
        for (id, count) in &recipe.cost {
            next.remove(id, *count)?;
        }
        Ok((next, data.stack(&recipe.out.0, recipe.out.1)))
    }

    /// El horno conserva el producto hasta que termine la fundición.
    pub fn consume(
        &mut self,
        data: &Data,
        index: usize,
        stations: &[String],
    ) -> Result<Stack, String> {
        let (next, product) = self.prepare(data, index, stations)?;
        *self = next;
        Ok(product)
    }

    pub fn craft(&mut self, data: &Data, index: usize, stations: &[String]) -> Result<(), String> {
        let (mut next, product) = self.prepare(data, index, stations)?;
        next.add(data, product)?;
        *self = next;
        Ok(())
    }
}
