pub mod print;

use std::{cmp::Ordering, fmt::Debug};

pub use anyhow::Error;
use anyhow::{anyhow, bail};
use jaq_core::{
    DataT, Exn, RunPtr,
    box_iter::box_once,
    load,
    native::{Filter, Fun, bome, v},
    ops,
};
pub use nbt2 as nbt;
use nbt2::{
    java_string::{JavaStr, SmallJavaString},
    prelude::*,
};

pub type Result<T, E = Error> = core::result::Result<T, E>;

#[derive(Clone, Debug)]
pub struct Val(pub OwnedTag);

impl PartialEq for Val {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (OwnedTag::Float(l), OwnedTag::Float(r)) => l.total_cmp(r) == Ordering::Equal,
            (OwnedTag::Double(l), OwnedTag::Double(r)) => l.total_cmp(r) == Ordering::Equal,
            (l, r) => l == r,
        }
    }
}

impl Eq for Val {}

#[allow(clippy::non_canonical_partial_ord_impl)]
impl PartialOrd for Val {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (&self.0, &other.0) {
            (OwnedTag::Float(l), OwnedTag::Float(r)) => Some(l.total_cmp(r)),
            (OwnedTag::Double(l), OwnedTag::Double(r)) => Some(l.total_cmp(r)),
            (l, r) => l.partial_cmp(r),
        }
    }
}

impl Ord for Val {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        match (&self.0, &other.0) {
            (OwnedTag::Float(l), OwnedTag::Float(r)) => l.total_cmp(r),
            (OwnedTag::Double(l), OwnedTag::Double(r)) => l.total_cmp(r),
            (l, r) => l.partial_cmp(r).unwrap(),
        }
    }
}

impl Val {
    pub fn len(&self) -> Option<usize> {
        match &self.0 {
            OwnedTag::ByteArray(v) => Some(v.len()),
            OwnedTag::String(v) => Some(v.len()),
            OwnedTag::List(v) => Some(v.len()),
            OwnedTag::Compound(v) => Some(v.len()),
            OwnedTag::IntArray(v) => Some(v.len()),
            OwnedTag::LongArray(v) => Some(v.len()),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len().is_some_and(|len| len == 0)
    }

    fn range_int(
        range: jaq_core::val::Range<&Self>,
    ) -> Result<jaq_core::val::Range<usize>, jaq_core::Error<Val>> {
        let f = |i: Option<&Self>| i.as_ref().map(|i| i.maybe_usize()).transpose();
        Ok(f(range.start)?..f(range.end)?)
    }
}

pub trait NbtExtension {
    type Error;

    fn maybe_i64(&self) -> Result<i64, Self::Error>;

    fn maybe_usize(&self) -> Result<usize, Self::Error>;

    fn len(&self) -> Option<usize>;

    fn is_empty(&self) -> bool {
        self.len().is_some_and(|len| len == 0)
    }
}

impl NbtExtension for OwnedTag {
    type Error = crate::Error;

    fn maybe_i64(&self) -> Result<i64, Self::Error> {
        match self {
            Self::Byte(v) => Ok(*v as i64),
            Self::Short(v) => Ok(*v as i64),
            Self::Int(v) => Ok(*v as i64),
            Self::Long(v) => Ok(*v),
            Self::Float(v) => {
                if *v == (*v as i64) as f32 {
                    Ok(*v as i64)
                } else {
                    Err(anyhow!("f32 conversion would be lossy"))
                }
            }
            Self::Double(v) => {
                if *v == (*v as i64) as f64 {
                    Ok(*v as i64)
                } else {
                    Err(anyhow!("f64 conversion would be lossy"))
                }
            }
            _ => Err(anyhow!("not a numeric type")),
        }
    }

    fn maybe_usize(&self) -> Result<usize, Self::Error> {
        match self {
            Self::Byte(v) => Ok(*v as usize),
            Self::Short(v) => Ok(*v as usize),
            Self::Int(v) => Ok(*v as usize),
            Self::Long(v) => Ok((*v).try_into()?),
            Self::Float(v) => {
                if *v == (*v as usize) as f32 {
                    Ok(*v as usize)
                } else {
                    Err(anyhow!("f32 conversion would be lossy"))
                }
            }
            Self::Double(v) => {
                if *v == (*v as usize) as f64 {
                    Ok(*v as usize)
                } else {
                    Err(anyhow!("f64 conversion would be lossy"))
                }
            }
            _ => Err(anyhow!("not a numeric type")),
        }
    }

    fn len(&self) -> Option<usize> {
        Some(match self {
            Self::ByteArray(v) => v.len(),
            Self::String(v) => v.len(),
            Self::List(v) => v.len(),
            Self::Compound(v) => v.len(),
            Self::IntArray(v) => v.len(),
            Self::LongArray(v) => v.len(),
            _ => return None,
        })
    }
}

impl NbtExtension for Val {
    type Error = jaq_core::Error<Val>;

    fn maybe_i64(&self) -> Result<i64, Self::Error> {
        self.0
            .maybe_i64()
            .map_err(|_| jaq_core::Error::typ(self.clone(), "Num"))
    }

    fn maybe_usize(&self) -> Result<usize, Self::Error> {
        self.0
            .maybe_usize()
            .map_err(|_| jaq_core::Error::typ(self.clone(), "Num"))
    }

    fn len(&self) -> Option<usize> {
        self.0.len()
    }
}

pub type ValR = jaq_core::ValR<Val>;
pub type ValX<'a> = jaq_core::ValX<'a, Val>;

impl std::fmt::Display for Val {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        print::write_snbt_string(f, &self.0, Default::default())?;
        Ok(())
    }
}

impl From<bool> for Val {
    fn from(value: bool) -> Self {
        Val(OwnedTag::Byte(if value { 1 } else { 0 }))
    }
}

impl From<jaq_core::val::Range<Self>> for Val {
    fn from(value: jaq_core::val::Range<Self>) -> Self {
        let mut map = Vec::new();
        if let Some(v) = value.start {
            map.push(("start".into(), v.0))
        }
        if let Some(v) = value.end {
            map.push(("end".into(), v.0))
        }
        Val(OwnedTag::Compound(map))
    }
}

impl From<isize> for Val {
    fn from(value: isize) -> Self {
        Val(OwnedTag::Int(value as i32))
    }
}

impl From<usize> for Val {
    fn from(value: usize) -> Self {
        if value > isize::MAX as usize {
            Val(OwnedTag::Long(value as i64))
        } else {
            Val(OwnedTag::Int(value as i32))
        }
    }
}

impl From<f64> for Val {
    fn from(value: f64) -> Self {
        Val(OwnedTag::Double(value))
    }
}

impl From<String> for Val {
    fn from(value: String) -> Self {
        Val(OwnedTag::String(value.into()))
    }
}

impl FromIterator<Self> for Val {
    fn from_iter<T: IntoIterator<Item = Self>>(iter: T) -> Self {
        Val(OwnedTag::List(iter.into_iter().map(|v| v.0).collect()))
    }
}

impl core::ops::Add for Val {
    type Output = ValR;

    fn add(self, rhs: Self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        fn concatl<T: Into<OwnedTag>>(
            mut a: OwnedList,
            b: impl IntoIterator<Item = T>,
        ) -> OwnedTag {
            for elem in b.into_iter() {
                a.push(elem.into());
            }
            OwnedTag::List(a)
        }

        fn concatr<T: Into<OwnedTag>>(a: impl IntoIterator<Item = T>, b: OwnedList) -> OwnedTag {
            let iter = a.into_iter();
            let mut list = OwnedList::End(Vec::new());
            for elem in iter.into_iter() {
                list.push(elem.into());
            }

            match b {
                OwnedList::End(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Byte(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Short(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Int(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Long(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Float(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Double(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::ByteArray(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::String(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::List(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::Compound(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::IntArray(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
                OwnedList::LongArray(v) => {
                    for elem in v.into_iter() {
                        list.push(elem.into());
                    }
                }
            }

            OwnedTag::List(list)
        }

        Ok(Val(match (self.0, rhs.0) {
            (Byte(a), Byte(b)) => Short(a as i16 + b as i16),
            (Byte(a), Short(b)) => Int(a as i32 + b as i32),
            (Byte(a), Int(b)) => Long(a as i64 + b as i64),
            (Byte(a), Long(b)) => Long(a as i64 + b),
            (Byte(a), Float(b)) => Double(a as f64 + b as f64),
            (Byte(a), Double(b)) => Double(a as f64 + b),
            (Short(a), Byte(b)) => Int(a as i32 + b as i32),
            (Short(a), Short(b)) => Int(a as i32 + b as i32),
            (Short(a), Int(b)) => Long(a as i64 + b as i64),
            (Short(a), Long(b)) => Long(a as i64 + b),
            (Short(a), Float(b)) => Double(a as f64 + b as f64),
            (Short(a), Double(b)) => Double(a as f64 + b),
            (Int(a), Byte(b)) => Long(a as i64 + b as i64),
            (Int(a), Short(b)) => Long(a as i64 + b as i64),
            (Int(a), Int(b)) => Long(a as i64 + b as i64),
            (Int(a), Long(b)) => Long(a as i64 + b),
            (Int(a), Float(b)) => Double(a as f64 + b as f64),
            (Int(a), Double(b)) => Double(a as f64 + b),
            (Long(a), Byte(b)) => Long(a + b as i64),
            (Long(a), Short(b)) => Long(a + b as i64),
            (Long(a), Int(b)) => Long(a + b as i64),
            (Long(a), Long(b)) => Long(a + b),
            (Long(a), Float(b)) => Double(a as f64 + b as f64),
            (Long(a), Double(b)) => Double(a as f64 + b),
            (Float(a), Byte(b)) => Double(a as f64 + b as f64),
            (Float(a), Short(b)) => Double(a as f64 + b as f64),
            (Float(a), Int(b)) => Double(a as f64 + b as f64),
            (Float(a), Long(b)) => Double(a as f64 + b as f64),
            (Float(a), Float(b)) => Double(a as f64 + b as f64),
            (Float(a), Double(b)) => Double(a as f64 + b),
            (Double(a), Byte(b)) => Double(a + b as f64),
            (Double(a), Short(b)) => Double(a + b as f64),
            (Double(a), Int(b)) => Double(a + b as f64),
            (Double(a), Long(b)) => Double(a + b as f64),
            (Double(a), Float(b)) => Double(a + b as f64),
            (Double(a), Double(b)) => Double(a + b),
            (String(a), String(b)) => {
                let mut s = SmallJavaString::with_capacity(a.len() + b.len());
                s.push_java_str(&a);
                s.push_java_str(&b);
                String(s)
            }
            (List(a), List(b)) => concatl(a, OwnedListIterator::new(b)),
            (List(a), ByteArray(b)) => concatl(a, b),
            (List(a), IntArray(b)) => concatl(a, b),
            (List(a), LongArray(b)) => concatl(a, b),
            (ByteArray(a), List(b)) => concatr(a, b),
            (IntArray(a), List(b)) => concatr(a, b),
            (LongArray(a), List(b)) => concatr(a, b),
            (Compound(a), Compound(b)) => {
                let mut map = a.clone();
                map.extend(b);
                Compound(map)
            }
            (l, r) => return Err(Error::math(Val(l), ops::Math::Add, Val(r))),
        }))
    }
}

impl core::ops::Sub for Val {
    type Output = ValR;

    fn sub(self, rhs: Self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match (self.0, rhs.0) {
            (Byte(a), Byte(b)) => Short(a as i16 - b as i16),
            (Byte(a), Short(b)) => Int(a as i32 - b as i32),
            (Byte(a), Int(b)) => Long(a as i64 - b as i64),
            (Byte(a), Long(b)) => Long(a as i64 - b),
            (Byte(a), Float(b)) => Double(a as f64 - b as f64),
            (Byte(a), Double(b)) => Double(a as f64 - b),
            (Short(a), Byte(b)) => Int(a as i32 - b as i32),
            (Short(a), Short(b)) => Int(a as i32 - b as i32),
            (Short(a), Int(b)) => Long(a as i64 - b as i64),
            (Short(a), Long(b)) => Long(a as i64 - b),
            (Short(a), Float(b)) => Double(a as f64 - b as f64),
            (Short(a), Double(b)) => Double(a as f64 - b),
            (Int(a), Byte(b)) => Long(a as i64 - b as i64),
            (Int(a), Short(b)) => Long(a as i64 - b as i64),
            (Int(a), Int(b)) => Long(a as i64 - b as i64),
            (Int(a), Long(b)) => Long(a as i64 - b),
            (Int(a), Float(b)) => Double(a as f64 - b as f64),
            (Int(a), Double(b)) => Double(a as f64 - b),
            (Long(a), Byte(b)) => Long(a - b as i64),
            (Long(a), Short(b)) => Long(a - b as i64),
            (Long(a), Int(b)) => Long(a - b as i64),
            (Long(a), Long(b)) => Long(a - b),
            (Long(a), Float(b)) => Double(a as f64 - b as f64),
            (Long(a), Double(b)) => Double(a as f64 - b),
            (Float(a), Byte(b)) => Double(a as f64 - b as f64),
            (Float(a), Short(b)) => Double(a as f64 - b as f64),
            (Float(a), Int(b)) => Double(a as f64 - b as f64),
            (Float(a), Long(b)) => Double(a as f64 - b as f64),
            (Float(a), Float(b)) => Double(a as f64 - b as f64),
            (Float(a), Double(b)) => Double(a as f64 - b),
            (Double(a), Byte(b)) => Double(a - b as f64),
            (Double(a), Short(b)) => Double(a - b as f64),
            (Double(a), Int(b)) => Double(a - b as f64),
            (Double(a), Long(b)) => Double(a - b as f64),
            (Double(a), Float(b)) => Double(a - b as f64),
            (Double(a), Double(b)) => Double(a - b),
            (List(mut a), List(b)) => {
                if !b.is_empty() {
                    retain_list(&mut a, |e| !list_contains(&b, e));
                }
                List(a)
            }
            (List(mut a), ByteArray(b)) => {
                if !b.is_empty() {
                    retain_list(&mut a, |e| !matches!(e, OwnedTag::Byte(e) if b.contains(e)));
                }
                List(a)
            }
            (List(mut a), IntArray(b)) => {
                if !b.is_empty() {
                    retain_list(&mut a, |e| !matches!(e, OwnedTag::Int(e) if b.contains(e)));
                }
                List(a)
            }
            (List(mut a), LongArray(b)) => {
                if !b.is_empty() {
                    retain_list(&mut a, |e| !matches!(e, OwnedTag::Long(e) if b.contains(e)));
                }
                List(a)
            }
            (ByteArray(mut a), List(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !list_contains(&b, &OwnedTag::Byte(*e)));
                }
                ByteArray(a)
            }
            (IntArray(mut a), List(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !list_contains(&b, &OwnedTag::Int(*e)));
                }
                IntArray(a)
            }
            (LongArray(mut a), List(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !list_contains(&b, &OwnedTag::Long(*e)));
                }
                LongArray(a)
            }
            (ByteArray(mut a), ByteArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(e));
                }
                ByteArray(a)
            }
            (ByteArray(mut a), IntArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(&(*e as i32)));
                }
                ByteArray(a)
            }
            (ByteArray(mut a), LongArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(&(*e as i64)));
                }
                ByteArray(a)
            }
            (IntArray(mut a), ByteArray(b)) => {
                if !b.is_empty() {
                    a.retain(|&e| e.try_into().map(|e| !b.contains(&e)).unwrap_or(true));
                }
                IntArray(a)
            }
            (IntArray(mut a), IntArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(e));
                }
                IntArray(a)
            }
            (IntArray(mut a), LongArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(&(*e as i64)));
                }
                IntArray(a)
            }
            (LongArray(mut a), ByteArray(b)) => {
                if !b.is_empty() {
                    a.retain(|&e| e.try_into().map(|e| !b.contains(&e)).unwrap_or(true));
                }
                LongArray(a)
            }
            (LongArray(mut a), IntArray(b)) => {
                if !b.is_empty() {
                    a.retain(|&e| e.try_into().map(|e| !b.contains(&e)).unwrap_or(true));
                }
                LongArray(a)
            }
            (LongArray(mut a), LongArray(b)) => {
                if !b.is_empty() {
                    a.retain(|e| !b.contains(e));
                }
                LongArray(a)
            }
            (l, r) => return Err(Error::math(Val(l), ops::Math::Sub, Val(r))),
        }))
    }
}

impl core::ops::Mul for Val {
    type Output = ValR;
    fn mul(self, rhs: Self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match (self.0, rhs.0) {
            (Byte(a), Byte(b)) => Short(a as i16 * b as i16),
            (Byte(a), Short(b)) => Int(a as i32 * b as i32),
            (Byte(a), Int(b)) => Long(a as i64 * b as i64),
            (Byte(a), Long(b)) => Long(a as i64 * b),
            (Byte(a), Float(b)) => Double(a as f64 * b as f64),
            (Byte(a), Double(b)) => Double(a as f64 * b),
            (Short(a), Byte(b)) => Int(a as i32 * b as i32),
            (Short(a), Short(b)) => Int(a as i32 * b as i32),
            (Short(a), Int(b)) => Long(a as i64 * b as i64),
            (Short(a), Long(b)) => Long(a as i64 * b),
            (Short(a), Float(b)) => Double(a as f64 * b as f64),
            (Short(a), Double(b)) => Double(a as f64 * b),
            (Int(a), Byte(b)) => Long(a as i64 * b as i64),
            (Int(a), Short(b)) => Long(a as i64 * b as i64),
            (Int(a), Int(b)) => Long(a as i64 * b as i64),
            (Int(a), Long(b)) => Long(a as i64 * b),
            (Int(a), Float(b)) => Double(a as f64 * b as f64),
            (Int(a), Double(b)) => Double(a as f64 * b),
            (Long(a), Byte(b)) => Long(a * b as i64),
            (Long(a), Short(b)) => Long(a * b as i64),
            (Long(a), Int(b)) => Long(a * b as i64),
            (Long(a), Long(b)) => Long(a * b),
            (Long(a), Float(b)) => Double(a as f64 * b as f64),
            (Long(a), Double(b)) => Double(a as f64 * b),
            (Float(a), Byte(b)) => Double(a as f64 * b as f64),
            (Float(a), Short(b)) => Double(a as f64 * b as f64),
            (Float(a), Int(b)) => Double(a as f64 * b as f64),
            (Float(a), Long(b)) => Double(a as f64 * b as f64),
            (Float(a), Float(b)) => Double(a as f64 * b as f64),
            (Float(a), Double(b)) => Double(a as f64 * b),
            (Double(a), Byte(b)) => Double(a * b as f64),
            (Double(a), Short(b)) => Double(a * b as f64),
            (Double(a), Int(b)) => Double(a * b as f64),
            (Double(a), Long(b)) => Double(a * b as f64),
            (Double(a), Float(b)) => Double(a * b as f64),
            (Double(a), Double(b)) => Double(a * b),
            (String(s), Byte(n)) => String(s.repeat(n as usize).into()),
            (String(s), Short(n)) => String(s.repeat(n as usize).into()),
            (String(s), Int(n)) => String(s.repeat(n as usize).into()),
            (String(s), Long(n)) => String(s.repeat(n as usize).into()),
            (Compound(a), Compound(b)) => {
                let mut map = a.clone();
                map.extend(b);
                Compound(map)
            }
            (l, r) => return Err(Error::math(Val(l), ops::Math::Mul, Val(r))),
        }))
    }
}

impl core::ops::Div for Val {
    type Output = ValR;

    fn div(self, rhs: Self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match (self.0, rhs.0) {
            (Byte(a), Byte(b)) => Double(a as f64 / b as f64),
            (Byte(a), Short(b)) => Double(a as f64 / b as f64),
            (Byte(a), Int(b)) => Double(a as f64 / b as f64),
            (Byte(a), Long(b)) => Double(a as f64 / b as f64),
            (Byte(a), Float(b)) => Double(a as f64 / b as f64),
            (Byte(a), Double(b)) => Double(a as f64 / b),
            (Short(a), Byte(b)) => Double(a as f64 / b as f64),
            (Short(a), Short(b)) => Double(a as f64 / b as f64),
            (Short(a), Int(b)) => Double(a as f64 / b as f64),
            (Short(a), Long(b)) => Double(a as f64 / b as f64),
            (Short(a), Float(b)) => Double(a as f64 / b as f64),
            (Short(a), Double(b)) => Double(a as f64 / b),
            (Int(a), Byte(b)) => Double(a as f64 / b as f64),
            (Int(a), Short(b)) => Double(a as f64 / b as f64),
            (Int(a), Int(b)) => Double(a as f64 / b as f64),
            (Int(a), Long(b)) => Double(a as f64 / b as f64),
            (Int(a), Float(b)) => Double(a as f64 / b as f64),
            (Int(a), Double(b)) => Double(a as f64 / b),
            (Long(a), Byte(b)) => Double(a as f64 / b as f64),
            (Long(a), Short(b)) => Double(a as f64 / b as f64),
            (Long(a), Int(b)) => Double(a as f64 / b as f64),
            (Long(a), Long(b)) => Double(a as f64 / b as f64),
            (Long(a), Float(b)) => Double(a as f64 / b as f64),
            (Long(a), Double(b)) => Double(a as f64 / b),
            (Float(a), Byte(b)) => Double(a as f64 / b as f64),
            (Float(a), Short(b)) => Double(a as f64 / b as f64),
            (Float(a), Int(b)) => Double(a as f64 / b as f64),
            (Float(a), Long(b)) => Double(a as f64 / b as f64),
            (Float(a), Float(b)) => Double(a as f64 / b as f64),
            (Float(a), Double(b)) => Double(a as f64 / b),
            (Double(a), Byte(b)) => Double(a / b as f64),
            (Double(a), Short(b)) => Double(a / b as f64),
            (Double(a), Int(b)) => Double(a / b as f64),
            (Double(a), Long(b)) => Double(a / b as f64),
            (Double(a), Float(b)) => Double(a / b as f64),
            (Double(a), Double(b)) => Double(a / b),
            (l, r) => return Err(Error::math(Val(l), ops::Math::Div, Val(r))),
        }))
    }
}

impl core::ops::Rem for Val {
    type Output = ValR;

    fn rem(self, rhs: Self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match (self.0, rhs.0) {
            (Byte(a), Byte(b)) => Short(a as i16 % b as i16),
            (Byte(a), Short(b)) => Int(a as i32 % b as i32),
            (Byte(a), Int(b)) => Long(a as i64 % b as i64),
            (Byte(a), Long(b)) => Long(a as i64 % b),
            (Byte(a), Float(b)) => Double(a as f64 % b as f64),
            (Byte(a), Double(b)) => Double(a as f64 % b),
            (Short(a), Byte(b)) => Int(a as i32 % b as i32),
            (Short(a), Short(b)) => Int(a as i32 % b as i32),
            (Short(a), Int(b)) => Long(a as i64 % b as i64),
            (Short(a), Long(b)) => Long(a as i64 % b),
            (Short(a), Float(b)) => Double(a as f64 % b as f64),
            (Short(a), Double(b)) => Double(a as f64 % b),
            (Int(a), Byte(b)) => Long(a as i64 % b as i64),
            (Int(a), Short(b)) => Long(a as i64 % b as i64),
            (Int(a), Int(b)) => Long(a as i64 % b as i64),
            (Int(a), Long(b)) => Long(a as i64 % b),
            (Int(a), Float(b)) => Double(a as f64 % b as f64),
            (Int(a), Double(b)) => Double(a as f64 % b),
            (Long(a), Byte(b)) => Long(a % b as i64),
            (Long(a), Short(b)) => Long(a % b as i64),
            (Long(a), Int(b)) => Long(a % b as i64),
            (Long(a), Long(b)) => Long(a % b),
            (Long(a), Float(b)) => Double(a as f64 % b as f64),
            (Long(a), Double(b)) => Double(a as f64 % b),
            (Float(a), Byte(b)) => Double(a as f64 % b as f64),
            (Float(a), Short(b)) => Double(a as f64 % b as f64),
            (Float(a), Int(b)) => Double(a as f64 % b as f64),
            (Float(a), Long(b)) => Double(a as f64 % b as f64),
            (Float(a), Float(b)) => Double(a as f64 % b as f64),
            (Float(a), Double(b)) => Double(a as f64 % b),
            (Double(a), Byte(b)) => Double(a % b as f64),
            (Double(a), Short(b)) => Double(a % b as f64),
            (Double(a), Int(b)) => Double(a % b as f64),
            (Double(a), Long(b)) => Double(a % b as f64),
            (Double(a), Float(b)) => Double(a % b as f64),
            (Double(a), Double(b)) => Double(a % b),
            (l, r) => return Err(Error::math(Val(l), ops::Math::Rem, Val(r))),
        }))
    }
}

impl core::ops::Neg for Val {
    type Output = ValR;

    fn neg(self) -> Self::Output {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match self.0 {
            Byte(n) => Byte(-n),
            Short(n) => Short(-n),
            Int(n) => Int(-n),
            Long(n) => Long(-n),
            Float(n) => Float(-n),
            Double(n) => Double(-n),
            n => return Err(Error::typ(Val(n), "Num")),
        }))
    }
}

pub fn defs() -> impl Iterator<Item = load::parse::Def<&'static str>> {
    load::parse(include_str!("defs.jq"), |p| p.defs())
        .unwrap()
        .into_iter()
}

pub fn funs<D: for<'a> DataT<V<'a> = Val>>() -> impl Iterator<Item = Fun<D>> {
    base().into_vec().into_iter().map(jaq_core::native::run)
}

fn base<D: for<'a> DataT<V<'a> = Val>>() -> Box<[Filter<RunPtr<D>>]> {
    use OwnedTag::*;
    use jaq_core::Error;

    Box::new([
        ("length", v(0), |cv| {
            bome(
                cv.1.len()
                    .map(|n| Val(Int(n as i32)))
                    .ok_or_else(|| Error::str(format!("@length called on {:?}", cv.1.0))),
            )
        }),
        ("@byte", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val(v.into())),
                Short(v) => i8::try_from(v)
                    .map_err(|_| Error::str("does not fit in byte"))
                    .map(|v| Val(v.into())),
                Int(v) => i8::try_from(v)
                    .map_err(|_| Error::str("does not fit in byte"))
                    .map(|v| Val(v.into())),
                Long(v) => i8::try_from(v)
                    .map_err(|_| Error::str("does not fit in byte"))
                    .map(|v| Val(v.into())),
                Float(v) if v == v as i8 as f32 => Ok(Val((v as i8).into())),
                Double(v) if v == v as i8 as f64 => Ok(Val((v as i8).into())),
                v => Err(Error::str(format!(
                    "@byte expected an integer but got {v:?} instead"
                ))),
            })
        }),
        ("@short", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val((v as i16).into())),
                Short(v) => Ok(Val(v.into())),
                Int(v) => i16::try_from(v)
                    .map_err(|_| Error::str("does not fit in short"))
                    .map(|v| Val(v.into())),
                Long(v) => i16::try_from(v)
                    .map_err(|_| Error::str("does not fit in short"))
                    .map(|v| Val(v.into())),
                Float(v) if v == v as i16 as f32 => Ok(Val((v as i16).into())),
                Double(v) if v == v as i16 as f64 => Ok(Val((v as i16).into())),
                v => Err(Error::str(format!(
                    "@short expected an integer but got {v:?} instead"
                ))),
            })
        }),
        ("@int", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val((v as i32).into())),
                Short(v) => Ok(Val((v as i32).into())),
                Int(v) => Ok(Val(v.into())),
                Long(v) => i32::try_from(v)
                    .map_err(|_| Error::str("does not fit in int"))
                    .map(|v| Val(v.into())),
                Float(v) if v == v as i32 as f32 => Ok(Val((v as i32).into())),
                Double(v) if v == v as i32 as f64 => Ok(Val((v as i32).into())),
                v => Err(Error::str(format!(
                    "@int expected an integer but got {v:?} instead"
                ))),
            })
        }),
        ("@long", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val((v as i64).into())),
                Short(v) => Ok(Val((v as i64).into())),
                Int(v) => Ok(Val((v as i64).into())),
                Long(v) => Ok(Val(v.into())),
                Float(v) if v == v as i64 as f32 => Ok(Val((v as i64).into())),
                Double(v) if v == v as i64 as f64 => Ok(Val((v as i64).into())),
                v => Err(Error::str(format!(
                    "@long expected an integer but got {v:?} instead"
                ))),
            })
        }),
        ("@float", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val((v as f32).into())),
                Short(v) => Ok(Val((v as f32).into())),
                Int(v) => Ok(Val((v as f32).into())),
                Long(v) => Ok(Val((v as f32).into())),
                Float(v) => Ok(Val(v.into())),
                Double(v) => Ok(Val((v as f32).into())),
                v => Err(Error::str(format!(
                    "@float expected a number but got {v:?} instead"
                ))),
            })
        }),
        ("@double", v(0), |cv| {
            bome(match cv.1.0 {
                Byte(v) => Ok(Val((v as f64).into())),
                Short(v) => Ok(Val((v as f64).into())),
                Int(v) => Ok(Val((v as f64).into())),
                Long(v) => Ok(Val((v as f64).into())),
                Float(v) => Ok(Val((v as f64).into())),
                Double(v) => Ok(Val(v.into())),
                v => Err(Error::str(format!(
                    "@double expected a number but got {v:?} instead"
                ))),
            })
        }),
        ("@uuid", v(0), |cv| {
            bome(match cv.1.0 {
                String(v) => v
                    .as_str()
                    .map_err(|e| {
                        Error::str(format!(
                            "cannot parse non-UTF-8 string {v:?} into a UUID: {e}"
                        ))
                    })
                    .and_then(|s| uuid_from_str(s).map_err(|e| Error::str(e.to_string())))
                    .map(|v| Val(IntArray(v.to_vec()))),
                v => Err(Error::str(format!(
                    "@uuid expected a String but got {v:?} instead"
                ))),
            })
        }),
        ("@uuid_string", v(0), |cv| {
            bome(match cv.1.0 {
                IntArray(a) if a.len() == 4 => {
                    let first = a[0];
                    let Ok(second_third) =
                        <[[u8; 2]; 2]>::try_from(a[1].to_be_bytes().as_chunks::<2>().0)
                    else {
                        unreachable!();
                    };
                    let [second, third] = second_third.map(i16::from_be_bytes);

                    let Ok(fourth_fifth) =
                        <[[u8; 2]; 2]>::try_from(a[2].to_be_bytes().as_chunks::<2>().0)
                    else {
                        unreachable!();
                    };
                    let [fourth, fifth_first_third] = fourth_fifth.map(i16::from_be_bytes);
                    let fifth_last_two_thirds = a[3];

                    Ok(Val(format!(
                        "{first:08x}-{second:04x}-{third:04x}-{fourth:04x}-{fifth_first_third:04x}{fifth_last_two_thirds:08x}",
                    )
                    .into()))
                }
                v => Err(Error::str(format!(
                    "@uuid_string expected an IntArray with 4 elements but got {v:?} instead"
                ))),
            })
        }),
        ("parse", v(0), |cv| {
            bome(match cv.1.0 {
                String(s) => {
                    if s.is_empty() {
                        Err(Error::str(
                            "parse expected a non-empty String but got an empty string",
                        ))
                    } else {
                        s.as_str()
                            .map_err(|e| {
                                Error::str(format!("Cannot parse non-UTF-8 String {s:?}: {e}"))
                            })
                            .and_then(|s| {
                                snbt_parser(SnbtDecodeOptions::JAVA_1_21_5)
                                    .parse(s)
                                    .map(Val)
                                    .map_err(|e| {
                                        Error::str(format!("Error parsing String {s:?}: {e}"))
                                    })
                            })
                    }
                }
                v => Err(Error::str(format!(
                    "@parse expected a non-empty String but got {v:?} instead"
                ))),
            })
        }),
        ("serialized_size", v(0), |cv| {
            bome(Ok(Val(OwnedTag::Long(
                cv.1.0.serialized_size().cast_signed(),
            ))))
        }),
    ])
}

impl jaq_core::ValT for Val {
    fn from_num(n: &str) -> jaq_core::ValR<Self> {
        use OwnedTag::*;

        if let Ok(n) = n.parse::<i64>() {
            return Ok(Val(if let Ok(n) = i8::try_from(n) {
                Byte(n)
            } else if let Ok(n) = i16::try_from(n) {
                Short(n)
            } else if let Ok(n) = i32::try_from(n) {
                Int(n)
            } else {
                Long(n)
            }));
        }

        if let Ok(n) = n.parse::<f64>() {
            return Ok(Val(Double(n)));
        }

        Ok(Val(String(n.into())))
    }

    fn from_map<I: IntoIterator<Item = (Self, Self)>>(iter: I) -> jaq_core::ValR<Self> {
        use OwnedTag::*;
        use jaq_core::Error;

        let mut map = Vec::new();
        for (k, v) in iter {
            let String(k) = k.0 else {
                return Err(Error::typ(k, "String"));
            };
            map.push((k, v.0));
        }

        Ok(Val(Compound(map)))
    }

    fn key_values(
        self,
    ) -> jaq_core::box_iter::BoxIter<'static, jaq_core::ValR<(Self, Self), Self>> {
        use OwnedTag::*;
        use jaq_core::Error;

        match self.0 {
            ByteArray(v) => Box::new(
                v.iter()
                    .copied()
                    .enumerate()
                    .map(|(i, n)| Ok((Val(Int(i.try_into().unwrap())), Val(Byte(n)))))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            IntArray(v) => Box::new(
                v.iter()
                    .copied()
                    .enumerate()
                    .map(|(i, n)| Ok((Val(Int(i.try_into().unwrap())), Val(Int(n)))))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            LongArray(v) => Box::new(
                v.iter()
                    .copied()
                    .enumerate()
                    .map(|(i, n)| Ok((Val(Int(i.try_into().unwrap())), Val(Long(n)))))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            List(v) => Box::new(
                OwnedListIterator::new(v)
                    .enumerate()
                    .map(|(i, n)| Ok((Val(Int(i.try_into().unwrap())), Val(n))))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            Compound(v) => Box::new(
                v.into_iter()
                    .map(|(k, v)| Ok((Val(String(k.to_owned())), Val(v.clone()))))
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            _ => box_once(Err(Error::typ(self, "Iter"))),
        }
    }

    fn values(self) -> Box<dyn Iterator<Item = jaq_core::ValR<Self>>> {
        use OwnedTag::*;
        use jaq_core::Error;

        match self.0 {
            ByteArray(v) => Box::new(
                v.into_iter()
                    .map(Byte)
                    .map(Val)
                    .map(Ok)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            IntArray(v) => Box::new(
                v.into_iter()
                    .map(Int)
                    .map(Val)
                    .map(Ok)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            LongArray(v) => Box::new(
                v.into_iter()
                    .map(Long)
                    .map(Val)
                    .map(Ok)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            List(v) => Box::new(
                OwnedListIterator::new(v)
                    .map(Val)
                    .map(Ok)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            Compound(v) => Box::new(
                v.into_iter()
                    .map(|(_, v)| Val(v))
                    .map(Ok)
                    .collect::<Vec<_>>()
                    .into_iter(),
            ),
            _ => box_once(Err(Error::typ(self, "Iter"))),
        }
    }

    fn index(self, index: &Self) -> jaq_core::ValR<Self> {
        use OwnedTag::*;
        use jaq_core::Error;

        match (self.0, index) {
            (ByteArray(v), idx) if let Ok(idx) = idx.maybe_usize() => v
                .get(idx)
                .copied()
                .map(Byte)
                .map(Val)
                .ok_or_else(|| Error::index(Val(ByteArray(v)), Val(Int(idx as i32)))),
            (IntArray(v), idx) if let Ok(idx) = idx.maybe_usize() => v
                .get(idx)
                .copied()
                .map(Int)
                .map(Val)
                .ok_or_else(|| Error::index(Val(IntArray(v)), Val(Int(idx as i32)))),
            (LongArray(v), idx) if let Ok(idx) = idx.maybe_usize() => v
                .get(idx)
                .copied()
                .map(Long)
                .map(Val)
                .ok_or_else(|| Error::index(Val(LongArray(v)), Val(Int(idx as i32)))),
            (List(v), idx) if let Ok(idx) = idx.maybe_usize() => match &v {
                OwnedList::End(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Byte(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Short(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Int(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Long(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Float(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Double(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::ByteArray(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::String(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::List(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::Compound(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::IntArray(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
                OwnedList::LongArray(v) => v.get(idx).cloned().map(OwnedTag::from).map(Val),
            }
            .ok_or_else(|| Error::index(Val(List(v)), Val(Int(idx as i32)))),
            (Compound(map), Val(String(k))) => map
                .iter()
                .find(|e| e.0 == *k)
                .map(|(_, v)| v)
                .cloned()
                .map(Val)
                .ok_or_else(|| Error::index(Val(Compound(map)), Val(String(k.to_owned())))),
            (o, k) => Err(Error::index(Val(o), k.clone())),
        }
    }

    fn range(self, range: jaq_core::val::Range<&Self>) -> jaq_core::ValR<Self> {
        use OwnedTag::*;
        use jaq_core::Error;

        let size = match &self.0 {
            ByteArray(v) => v.len(),
            IntArray(v) => v.len(),
            LongArray(v) => v.len(),
            List(v) => v.len(),
            _ => return Err(Error::typ(self, "List")),
        };

        let start = range
            .start
            .map(|start| start.0.maybe_i64())
            .unwrap_or(Ok(0))
            .map(|n| {
                if n < 0 {
                    (size as i64 + n) as usize
                } else {
                    n as usize
                }
            })
            .map_err(Error::str)?;

        let end = range
            .end
            .map(|end| end.0.maybe_i64())
            .unwrap_or(Ok(size as i64))
            .map(|n| {
                if n < 0 {
                    (size as i64 + n) as usize
                } else {
                    n as usize + 1
                }
            })
            .map_err(Error::str)?;

        Ok(Val(match self.0 {
            ByteArray(v) => ByteArray(v.iter().take(end).skip(start).copied().collect::<Vec<_>>()),
            IntArray(v) => IntArray(v.iter().take(end).skip(start).copied().collect::<Vec<_>>()),
            LongArray(v) => LongArray(v.iter().take(end).skip(start).copied().collect::<Vec<_>>()),
            List(v) => {
                let list = OwnedListIterator::new(v).take(end).skip(start).collect();
                List(list)
            }
            _ => return Err(Error::typ(self, "List")),
        }))
    }

    fn map_values<'a, I: Iterator<Item = jaq_core::ValX<'a, Self>>>(
        self,
        opt: jaq_core::path::Opt,
        f: impl Fn(Self) -> I,
    ) -> jaq_core::ValX<'a, Self> {
        use OwnedTag::*;
        use jaq_core::Error;

        Ok(Val(match self.0 {
            ByteArray(v) => {
                let mut list = OwnedList::End(Vec::new());
                for value in v.iter().copied().map(Byte).map(Val).flat_map(f) {
                    match value {
                        Ok(value) => {
                            list.push(value.0);
                        }
                        Err(e) => {
                            return opt.fail(Val(ByteArray(v)), |_| e);
                        }
                    }
                }
                OwnedTag::List(list)
            }
            IntArray(v) => {
                let mut list = OwnedList::End(Vec::new());
                for value in v.iter().copied().map(Int).map(Val).flat_map(f) {
                    match value {
                        Ok(value) => {
                            list.push(value.0);
                        }
                        Err(e) => {
                            return opt.fail(Val(IntArray(v)), |_| e);
                        }
                    }
                }
                OwnedTag::List(list)
            }
            LongArray(v) => {
                let mut list = OwnedList::End(Vec::new());
                for value in v.iter().copied().map(Long).map(Val).flat_map(f) {
                    match value {
                        Ok(value) => {
                            list.push(value.0);
                        }
                        Err(e) => {
                            return opt.fail(Val(LongArray(v)), |_| e);
                        }
                    }
                }
                OwnedTag::List(list)
            }
            List(v) => {
                let mut list = OwnedList::End(Vec::new());
                for value in OwnedListIterator::new(v.clone()).map(Val).flat_map(f) {
                    match value {
                        Ok(value) => {
                            list.push(value.0);
                        }
                        Err(e) => {
                            return opt.fail(Val(List(v)), |_| e);
                        }
                    }
                }
                OwnedTag::List(list)
            }
            Compound(v) => {
                let mut map = Vec::new();
                for e in v
                    .into_iter()
                    .filter_map(|(k, v)| f(Val(v)).next().map(|v| Ok::<_, Exn<_>>((k, v?))))
                {
                    let (k, v) = e?;
                    map.push((k, v.0));
                }

                nbt2::util::compound::deduplicate_compound(&mut map);

                Compound(map)
            }
            v => return opt.fail(Val(v), |v| Exn::from(Error::typ(v, "Iter"))),
        }))
    }

    fn map_index<'a, I: Iterator<Item = jaq_core::ValX<'a, Self>>>(
        self,
        index: &Self,
        opt: jaq_core::path::Opt,
        f: impl Fn(Self) -> I,
    ) -> jaq_core::ValX<'a, Self> {
        use OwnedTag::*;
        use jaq_core::Error;

        match (self.0.clone(), index) {
            (ByteArray(v), idx) if let Ok(idx) = idx.maybe_usize() => {
                let Some(e) = v.get(idx).copied() else {
                    return opt.fail(self, |_| {
                        Exn::from(Error::index(Val(ByteArray(v)), Val(Int(idx as i32))))
                    });
                };
                match f(Val(Byte(e))).next().transpose() {
                    Ok(Some(Val(Byte(e)))) => {
                        let mut bm = v.to_vec();
                        bm[idx] = e;
                        Ok(Val(ByteArray(bm)))
                    }
                    Ok(Some(e)) => opt.fail(self, |_| Exn::from(jaq_core::Error::typ(e, "Long"))),
                    Ok(None) => {
                        let mut bm = v.to_vec();
                        bm.remove(idx);
                        Ok(Val(ByteArray(bm)))
                    }
                    Err(e) => opt.fail(self, |_| e),
                }
            }
            (IntArray(mut v), idx) if let Ok(idx) = idx.maybe_usize() => {
                let Some(mr) = v.get_mut(idx) else {
                    return opt.fail(self, |_| {
                        Exn::from(Error::index(Val(IntArray(v)), Val(Int(idx as i32))))
                    });
                };
                let e = std::mem::take(mr);
                match f(Val(Int(e))).next().transpose() {
                    Ok(Some(Val(Int(e)))) => {
                        v[idx] = e;
                        Ok(Val(IntArray(v)))
                    }
                    Ok(Some(e)) => opt.fail(self, |_| Exn::from(jaq_core::Error::typ(e, "Long"))),
                    Ok(None) => {
                        v.remove(idx);
                        Ok(Val(IntArray(v)))
                    }
                    Err(e) => opt.fail(self, |_| e),
                }
            }
            (LongArray(mut v), idx) if let Ok(idx) = idx.maybe_usize() => {
                let Some(mr) = v.get_mut(idx) else {
                    return opt.fail(self, |_| {
                        Exn::from(Error::index(Val(LongArray(v)), Val(Int(idx as i32))))
                    });
                };
                let e = std::mem::take(mr);
                match f(Val(Long(e))).next().transpose() {
                    Ok(Some(Val(Long(e)))) => {
                        v[idx] = e;
                        Ok(Val(LongArray(v)))
                    }
                    Ok(Some(e)) => opt.fail(self, |_| Exn::from(jaq_core::Error::typ(e, "Long"))),
                    Ok(None) => {
                        v.remove(idx);
                        Ok(Val(LongArray(v)))
                    }
                    Err(e) => opt.fail(self, |_| e),
                }
            }
            (List(mut v), idx) if let Ok(idx) = idx.maybe_usize() => {
                let Some(e) = (match &mut v {
                    OwnedList::End(v) => v.get_mut(idx).map(|_| Val(OwnedTag::End)),
                    OwnedList::Byte(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::Short(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::Int(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::Long(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::Float(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::Double(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::ByteArray(v) => {
                        v.get_mut(idx).map(|e| Val(std::mem::take(e).into()))
                    }
                    OwnedList::String(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::List(v) => v
                        .get_mut(idx)
                        .map(|e| Val(std::mem::replace(e, OwnedList::End(Vec::new())).into())),
                    OwnedList::Compound(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::IntArray(v) => v.get_mut(idx).map(|e| Val(std::mem::take(e).into())),
                    OwnedList::LongArray(v) => {
                        v.get_mut(idx).map(|e| Val(std::mem::take(e).into()))
                    }
                }) else {
                    return opt.fail(self, |_| {
                        Exn::from(Error::index(Val(List(v)), Val(Int(idx as i32))))
                    });
                };
                match f(e).next().transpose() {
                    Ok(Some(e)) => {
                        match &mut v {
                            OwnedList::End(v) if let End = e.0 => {}
                            OwnedList::Byte(v) if let Byte(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Short(v) if let Short(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Int(v) if let Int(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Long(v) if let Long(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Float(v) if let Float(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Double(v) if let Double(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::ByteArray(v) if let ByteArray(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::String(v) if let String(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::List(v) if let List(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::Compound(v) if let Compound(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::IntArray(v) if let IntArray(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            OwnedList::LongArray(v) if let LongArray(e) = e.0 => {
                                v.get_mut(idx).map(|mr| std::mem::replace(mr, e)).unwrap();
                            }
                            v => {
                                let mut het = OwnedList::Compound(Vec::new());
                                let mut iter = OwnedListIterator::new(std::mem::replace(
                                    v,
                                    OwnedList::End(Vec::new()),
                                ));

                                for _ in 0..idx {
                                    het.push(iter.next().unwrap());
                                }

                                het.push(e.0);
                                iter.next().unwrap();

                                for elem in iter {
                                    het.push(elem);
                                }

                                return Ok(Val(List(het)));
                            }
                        };
                        Ok(Val(List(v)))
                    }
                    Ok(None) => {
                        match &mut v {
                            OwnedList::End(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Byte(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Short(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Int(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Long(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Float(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Double(v) => {
                                v.remove(idx);
                            }
                            OwnedList::ByteArray(v) => {
                                v.remove(idx);
                            }
                            OwnedList::String(v) => {
                                v.remove(idx);
                            }
                            OwnedList::List(v) => {
                                v.remove(idx);
                            }
                            OwnedList::Compound(v) => {
                                v.remove(idx);
                            }
                            OwnedList::IntArray(v) => {
                                v.remove(idx);
                            }
                            OwnedList::LongArray(v) => {
                                v.remove(idx);
                            }
                        }
                        Ok(Val(List(v)))
                    }
                    Err(e) => opt.fail(self, |_| e),
                }
            }
            (Compound(mut map), Val(String(k))) => {
                let Some(idx) = map.iter().position(|t| &t.0 == k) else {
                    return opt.fail(self, |_| {
                        Exn::from(Error::index(Val(Compound(map)), Val(String(k.to_owned()))))
                    });
                };

                match f(Val(std::mem::replace(&mut map[idx].1, OwnedTag::End)))
                    .next()
                    .transpose()
                {
                    Ok(Some(v)) => {
                        map[idx].1 = v.0;
                        Ok(Val(Compound(map)))
                    }
                    Ok(None) => {
                        map.retain(|(ok, _)| k != ok);
                        Ok(Val(Compound(map)))
                    }
                    Err(e) => opt.fail(self, |_| e),
                }
            }
            (o, k) => opt.fail(self, |_| Exn::from(Error::index(Val(o.clone()), k.clone()))),
        }
    }

    fn map_range<'a, I: Iterator<Item = jaq_core::ValX<'a, Self>>>(
        self,
        range: jaq_core::val::Range<&Self>,
        opt: jaq_core::path::Opt,
        f: impl Fn(Self) -> I,
    ) -> jaq_core::ValX<'a, Self> {
        let (start, end) = match Self::range_int(range) {
            Ok(range) => (range.start, range.end),
            Err(e) => return opt.fail(self, |_| Exn::from(e)),
        };

        match self.0 {
            OwnedTag::String(s) => {
                let s = match (start, end) {
                    (None, None) => s,
                    (None, Some(end)) => s[..end].into(),
                    (Some(start), None) => s[start..].into(),
                    (Some(start), Some(end)) => s[start..end].into(),
                };
                let y = f(Val(OwnedTag::String(s))).next();
                Ok(y.transpose()?
                    .unwrap_or_else(|| Val(OwnedTag::String(SmallJavaString::new()))))
            }
            OwnedTag::ByteArray(v) => {
                let v = match (start, end) {
                    (None, None) => v.to_vec(),
                    (None, Some(end)) => v[..end].to_vec(),
                    (Some(start), None) => v[start..].to_vec(),
                    (Some(start), Some(end)) => v[start..end].to_vec(),
                };
                let y = f(Val(OwnedTag::ByteArray(v))).next();
                Ok(y.transpose()?
                    .unwrap_or_else(|| Val(OwnedTag::ByteArray(Vec::new()))))
            }
            OwnedTag::IntArray(v) => {
                let v = match (start, end) {
                    (None, None) => v,
                    (None, Some(end)) => v[..end].to_vec(),
                    (Some(start), None) => v[start..].to_vec(),
                    (Some(start), Some(end)) => v[start..end].to_vec(),
                };
                let y = f(Val(OwnedTag::IntArray(v))).next();
                Ok(y.transpose()?
                    .unwrap_or_else(|| Val(OwnedTag::IntArray(Vec::new()))))
            }
            OwnedTag::LongArray(v) => {
                let v = match (start, end) {
                    (None, None) => v,
                    (None, Some(end)) => v[..end].to_vec(),
                    (Some(start), None) => v[start..].to_vec(),
                    (Some(start), Some(end)) => v[start..end].to_vec(),
                };
                let y = f(Val(OwnedTag::LongArray(v))).next();
                Ok(y.transpose()?
                    .unwrap_or_else(|| Val(OwnedTag::LongArray(Vec::new()))))
            }
            OwnedTag::List(v) => {
                let v = match (start, end) {
                    (None, None) => v,
                    (None, Some(end)) => {
                        let mut vec = OwnedList::End(Vec::new());
                        for elem in OwnedListIterator::new(v).take(end) {
                            vec.push(elem);
                        }
                        vec
                    }
                    (Some(start), None) => {
                        let mut vec = OwnedList::End(Vec::new());
                        for elem in OwnedListIterator::new(v).skip(start) {
                            vec.push(elem);
                        }
                        vec
                    }
                    (Some(start), Some(end)) => {
                        let mut vec = OwnedList::End(Vec::new());
                        for elem in OwnedListIterator::new(v).take(end).skip(start) {
                            vec.push(elem);
                        }
                        vec
                    }
                };
                let y = f(Val(OwnedTag::List(v))).next();
                Ok(y.transpose()?
                    .unwrap_or(Val(OwnedTag::List(OwnedList::End(Vec::new())))))
            }
            _ => opt.fail(self, |v| Exn::from(jaq_core::Error::typ(v, "List"))),
        }
    }

    fn as_bool(&self) -> bool {
        !matches!(self, Val(OwnedTag::Byte(0)))
    }

    fn into_string(self) -> Self {
        Val(OwnedTag::String(self.to_string().into()))
    }
}

impl jaq_std::ValT for Val {
    fn into_seq<S: FromIterator<Self>>(self) -> Result<S, Self> {
        use OwnedTag::*;

        match self.0 {
            ByteArray(a) => Ok(a.iter().copied().map(Byte).map(Val).collect()),
            IntArray(a) => Ok(a.iter().copied().map(Int).map(Val).collect()),
            LongArray(a) => Ok(a.iter().copied().map(Long).map(Val).collect()),
            List(a) => Ok(OwnedListIterator::new(a).map(Val).collect()),
            _ => Err(self),
        }
    }

    fn is_int(&self) -> bool {
        use OwnedTag::*;
        matches!(self.0, Byte(_) | Short(_) | Int(_) | Long(_))
    }

    fn as_isize(&self) -> Option<isize> {
        match self.0 {
            OwnedTag::Byte(n) => Some(n as isize),
            OwnedTag::Short(n) => Some(n as isize),
            OwnedTag::Int(n) => Some(n as isize),
            OwnedTag::Long(n) => n.try_into().ok(),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self.0 {
            OwnedTag::Byte(n) => Some(n as f64),
            OwnedTag::Short(n) => Some(n as f64),
            OwnedTag::Int(n) => Some(n as f64),
            OwnedTag::Long(n) => Some(n as f64),
            OwnedTag::Float(n) => Some(n as f64),
            OwnedTag::Double(n) => Some(n),
            _ => None,
        }
    }

    fn is_utf8_str(&self) -> bool {
        matches!(self.0, OwnedTag::String(_))
    }

    fn as_bytes(&self) -> Option<&[u8]> {
        match &self.0 {
            OwnedTag::String(s) => Some(s.as_bytes()),
            _ => None,
        }
    }

    fn as_sub_str(&self, sub: &[u8]) -> Self {
        if !sub.is_empty()
            && let OwnedTag::String(s) = &self.0
        {
            let bytes = s.as_bytes();
            for window in bytes.windows(sub.len()) {
                if window == sub {
                    return Val(OwnedTag::String(
                        JavaStr::from_full_utf8(bytes).unwrap().into(),
                    ));
                }
            }
        }

        panic!()
    }

    fn from_utf8_bytes(b: impl AsRef<[u8]> + Send + 'static) -> Self {
        Val(OwnedTag::String(
            JavaStr::from_full_utf8(b.as_ref()).unwrap().into(),
        ))
    }
}

pub fn uuid_from_str(name: &str) -> Result<[i32; 4]> {
    // 32 hex digits + 4 dashes
    let len = name.len();
    if len > 36 {
        bail!("UUID should contain at most 32 hexadecimal digits and 4 dashes");
    }

    let mut dashes = name
        .chars()
        .enumerate()
        .filter(|(_, c)| *c == '-')
        .map(|(i, _)| i);

    let Some(dash_1) = dashes.next() else {
        bail!("UUID contains none of 4 expected dashes");
    };
    let Some(dash_2) = dashes.next() else {
        bail!("UUID only contains 1 of 4 expected dashes");
    };
    let Some(dash_3) = dashes.next() else {
        bail!("UUID only contains 2 of 4 expected dashes");
    };
    let Some(dash_4) = dashes.next() else {
        bail!("UUID only contains 3 of 4 expected dashes");
    };

    if dashes.next().is_some() {
        bail!("UUID contains more than 4 expected dashes");
    }

    let mut msb = u64::from_str_radix(&name[..dash_1], 16)? & 0xFFFF_FFFF;
    msb <<= 16;
    msb |= u64::from_str_radix(&name[dash_1 + 1..dash_2], 16)? & 0xFFFF;
    msb <<= 16;
    msb |= u64::from_str_radix(&name[dash_2 + 1..dash_3], 16)? & 0xFFFF;

    let mut lsb = u64::from_str_radix(&name[dash_3 + 1..dash_4], 16)? & 0xFFFF;
    lsb <<= 48;
    lsb |= u64::from_str_radix(&name[dash_4 + 1..], 16)? & 0xFFFF_FFFF_FFFF;

    let &[a, b] = msb.to_be_bytes().as_chunks::<4>().0 else {
        unreachable!()
    };
    let &[c, d] = lsb.to_be_bytes().as_chunks::<4>().0 else {
        unreachable!()
    };

    Ok([a, b, c, d].map(i32::from_be_bytes))
}

pub struct OwnedListIterator {
    inner: OwnedList,
    idx: usize,
}

impl OwnedListIterator {
    pub fn new(list: OwnedList) -> Self {
        Self {
            inner: list,
            idx: 0,
        }
    }
}

impl Iterator for OwnedListIterator {
    type Item = OwnedTag;

    fn next(&mut self) -> Option<Self::Item> {
        if let Some(v) = match &mut self.inner {
            OwnedList::End(v) => v.get(self.idx).map(|_| OwnedTag::End),
            OwnedList::Byte(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::Short(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::Int(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::Long(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::Float(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::Double(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::ByteArray(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::String(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::List(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::replace(v, OwnedList::End(Vec::new())))),
            OwnedList::Compound(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::IntArray(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
            OwnedList::LongArray(v) => v
                .get_mut(self.idx)
                .map(|v| OwnedTag::from(std::mem::take(v))),
        } {
            self.idx += 1;
            Some(v)
        } else {
            None
        }
    }
}

fn retain_list(list: &mut OwnedList, predicate: impl Fn(&OwnedTag) -> bool) {
    match list {
        OwnedList::End(v) => v.retain(|_| predicate(&OwnedTag::End)),
        OwnedList::Byte(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::Short(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::Int(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::Long(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::Float(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::Double(v) => v.retain(|e| predicate(&OwnedTag::from(*e))),
        OwnedList::ByteArray(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
        OwnedList::String(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
        OwnedList::List(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
        OwnedList::Compound(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
        OwnedList::IntArray(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
        OwnedList::LongArray(v) => v.retain(|e| predicate(&OwnedTag::from(e.clone()))),
    }
}

fn list_contains(list: &OwnedList, elem: &OwnedTag) -> bool {
    match list {
        OwnedList::End(v) if let OwnedTag::End = elem => !v.is_empty(),
        OwnedList::Byte(v) if let OwnedTag::Byte(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Short(v) if let OwnedTag::Short(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Int(v) if let OwnedTag::Int(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Long(v) if let OwnedTag::Long(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Float(v) if let OwnedTag::Float(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Double(v) if let OwnedTag::Double(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::ByteArray(v) if let OwnedTag::ByteArray(rhs) = elem => {
            v.iter().any(|lhs| lhs == rhs)
        }
        OwnedList::String(v) if let OwnedTag::String(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::List(v) if let OwnedTag::List(rhs) = elem => v.iter().any(|lhs| lhs == rhs),
        OwnedList::Compound(v) if let OwnedTag::Compound(rhs) = elem => {
            v.iter().any(|lhs| lhs == rhs)
        }
        OwnedList::Compound(v) => v
            .iter()
            .any(|lhs| lhs.len() == 1 && lhs[0].0.is_empty() && lhs[0].1 == *elem),
        OwnedList::IntArray(v) if let OwnedTag::IntArray(rhs) = elem => {
            v.iter().any(|lhs| lhs == rhs)
        }
        OwnedList::LongArray(v) if let OwnedTag::LongArray(rhs) = elem => {
            v.iter().any(|lhs| lhs == rhs)
        }
        _ => false,
    }
}
